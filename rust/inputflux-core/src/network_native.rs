//! Read-only IP Helper and Network List Manager observations.
use crate::models::Answer;
use serde_json::{Value, json};
use std::{collections::BTreeMap, ffi::c_void, ptr, slice};
use windows::Win32::{
    Foundation::ERROR_BUFFER_OVERFLOW,
    NetworkManagement::IpHelper::*,
    Networking::{
        NetworkListManager::*,
        WinSock::{AF_INET, AF_INET6, AF_UNSPEC},
    },
    System::{
        Com::*,
        SystemInformation::{GetSystemTimeAsFileTime, GetTickCount64},
    },
};
struct Table(*mut c_void);
impl Drop for Table {
    fn drop(&mut self) {
        // SAFETY: this guard owns an IP Helper allocation returned by a successful call.
        unsafe { FreeMibTable(self.0) };
    }
}
fn utf8(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|v| *v == 0).unwrap_or(s.len())])
}
pub fn observe(routes: bool) -> Answer {
    let mut table = ptr::null_mut();
    // SAFETY: Windows initializes the table pointer and allocates its complete
    // flexible array; Table owns that allocation until all borrowed rows are copied.
    if unsafe { GetIfTable2(&mut table) }.0 != 0 {
        return Err("GetIfTable2 failed".into());
    }
    let _table = Table(table.cast());
    // SAFETY: successful GetIfTable2 returned NumEntries initialized rows.
    let interfaces = unsafe {
        slice::from_raw_parts(
            ptr::addr_of!((*table).Table).cast::<MIB_IF_ROW2>(),
            (*table).NumEntries as usize,
        )
    };
    // SAFETY: both functions have no pointers or mutable process state arguments.
    let (tick, wall) = unsafe { (GetTickCount64(), GetSystemTimeAsFileTime()) };
    let observed = (((wall.dwHighDateTime as u64) << 32) | wall.dwLowDateTime as u64) / 10000;
    let observed = observed as i64 - 11644473600000;
    let mut families = BTreeMap::<u32, (bool, bool)>::new();
    let mut bytes = 16384u32;
    let mut memory = vec![0usize; (bytes as usize).div_ceil(std::mem::size_of::<usize>())];
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    // SAFETY: usize storage supplies the required alignment and byte capacity.
    // All adapter/list pointers remain within this live OS-filled allocation.
    let mut result = unsafe {
        GetAdaptersAddresses(
            AF_UNSPEC.0 as u32,
            flags,
            None,
            Some(memory.as_mut_ptr().cast()),
            &mut bytes,
        )
    };
    if result == ERROR_BUFFER_OVERFLOW.0 {
        memory.resize((bytes as usize).div_ceil(std::mem::size_of::<usize>()), 0);
        // SAFETY: retry uses the new capacity requested by the first Windows call.
        result = unsafe {
            GetAdaptersAddresses(
                AF_UNSPEC.0 as u32,
                flags,
                None,
                Some(memory.as_mut_ptr().cast()),
                &mut bytes,
            )
        };
    }
    if result == 0 {
        let mut next = memory.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        // SAFETY: successful GetAdaptersAddresses supplies valid linked records
        // and socket addresses whose storage remains owned by memory above.
        unsafe {
            while let Some(adapter) = next.as_ref() {
                let family = families
                    .entry(adapter.Anonymous1.Anonymous.IfIndex)
                    .or_default();
                let mut unicast = adapter.FirstUnicastAddress;
                while let Some(address) = unicast.as_ref() {
                    if let Some(socket) = address.Address.lpSockaddr.as_ref() {
                        if socket.sa_family == AF_INET {
                            family.0 = true;
                        }
                        if socket.sa_family == AF_INET6 {
                            family.1 = true;
                        }
                    }
                    unicast = address.Next;
                }
                next = adapter.Next;
            }
        }
    }
    let mut costs = BTreeMap::<u64, u64>::new();
    let mut table = ptr::null_mut();
    // SAFETY: Windows initializes the optional route allocation. Failure leaves
    // auto-selection without route costs, as with the previous native collector.
    if routes && unsafe { GetIpForwardTable2(AF_UNSPEC, &mut table) }.0 == 0 {
        let _routes = Table(table.cast());
        // SAFETY: the successful route table owns exactly NumEntries valid rows;
        // union family/LUID fields are the Windows-documented common members.
        unsafe {
            for route in slice::from_raw_parts(
                ptr::addr_of!((*table).Table).cast::<MIB_IPFORWARD_ROW2>(),
                (*table).NumEntries as usize,
            ) {
                if route.DestinationPrefix.PrefixLength != 0
                    || route.ValidLifetime == 0
                    || route.Loopback
                {
                    continue;
                }
                let mut ip = MIB_IPINTERFACE_ROW::default();
                InitializeIpInterfaceEntry(&mut ip);
                ip.Family = route.DestinationPrefix.Prefix.si_family;
                ip.InterfaceLuid = route.InterfaceLuid;
                if GetIpInterfaceEntry(&mut ip).0 != 0 || !ip.Connected || ip.DisableDefaultRoutes {
                    continue;
                }
                let cost = u64::from(route.Metric) + u64::from(ip.Metric);
                let value = costs.entry(route.InterfaceLuid.Value).or_insert(cost);
                *value = (*value).min(cost);
            }
        }
    }
    let mut rows = Vec::new();
    for r in interfaces {
        if r.Type == 24 {
            continue;
        }
        // SAFETY: Value is the documented integer view of NET_LUID_LH.
        let luid = unsafe { r.InterfaceLuid.Value };
        let family = families.get(&r.InterfaceIndex).copied().unwrap_or_default();
        rows.push(json!({"id":luid.to_string(),"index":r.InterfaceIndex,"luid":luid,"name":utf8(&r.Alias),"description":utf8(&r.Description),"up":r.OperStatus.0==1,"physical":r.InterfaceAndOperStatusFlags._bitfield&1!=0,"type":r.Type,"ipv4_configured":family.0,"ipv6_configured":family.1,"default_cost":costs.get(&luid).copied().unwrap_or(u64::MAX),"in_octets":r.InOctets,"out_octets":r.OutOctets,"mac":if r.PhysicalAddressLength==6{json!(&r.PhysicalAddress[..6])}else{Value::Null}}));
    }
    let mut ipv4 = Value::Null;
    let mut ipv6 = Value::Null;
    // SAFETY: COM is initialized on this worker thread and balanced only for a
    // successful initialization. A pre-existing apartment is preserved.
    let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    if com.is_ok() || com.0 == 0x80010106u32 as i32 {
        // SAFETY: the system NLM COM class is created without aggregation; its
        // typed interface owns and releases its reference before apartment cleanup.
        unsafe {
            if let Ok(manager) =
                CoCreateInstance::<_, INetworkListManager>(&NetworkListManager, None, CLSCTX_ALL)
                && let Ok(c) = manager.GetConnectivity()
            {
                ipv4 = json!(c.0 & NLM_CONNECTIVITY_IPV4_INTERNET.0 != 0);
                ipv6 = json!(c.0 & NLM_CONNECTIVITY_IPV6_INTERNET.0 != 0);
            }
        }
        if com.is_ok() {
            // SAFETY: balances this function's successful CoInitializeEx.
            unsafe { CoUninitialize() };
        }
    }
    Ok(
        json!({"interfaces":rows,"tick":tick,"observed_ms":observed,"ipv4_internet":ipv4,"ipv6_internet":ipv6}),
    )
}
