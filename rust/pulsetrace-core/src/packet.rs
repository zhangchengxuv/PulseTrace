#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Result {
    Accepted,
    NonIp,
    Truncated,
    Malformed,
    UnknownDirection,
    UnsupportedLink,
    UnsupportedJumbogram,
    OffloadSuspected,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Count {
    pub result: Result,
    pub family: u32,
    pub upload: u8,
    pub ip_bytes: u32,
    pub header_offset: u32,
}

impl Count {
    fn fail(result: Result) -> Self {
        Self {
            result,
            family: 0,
            upload: 0,
            ip_bytes: 0,
            header_offset: 0,
        }
    }
}

/// Examines only link/IP headers. No payload or address is retained.
pub fn account(p: &[u8], wire: u32, mac: &[u8; 6], link: i32) -> Count {
    use self::Result::*;
    let word = |i: usize| u32::from(u16::from_be_bytes([p[i], p[i + 1]]));
    let (mut offset, mut ether, source, destination, multicast, padding);
    if link == 1 {
        if p.len() < 14 || wire < 14 {
            return Count::fail(Truncated);
        }
        source = mac == &p[6..12];
        destination = mac == &p[..6];
        multicast = p[0] & 1 != 0;
        offset = 14;
        ether = word(12);
        padding = 46;
        let mut tags = 0;
        while ether == 0x8100 || ether == 0x88a8 {
            tags += 1;
            if tags > 2 {
                return Count::fail(UnsupportedLink);
            }
            if p.len() < offset + 4 {
                return Count::fail(Truncated);
            }
            ether = word(offset + 2);
            offset += 4;
        }
    } else if link == 105 {
        if p.len() < 24 || wire < 24 {
            return Count::fail(Truncated);
        }
        let control = u16::from_le_bytes([p[0], p[1]]);
        if control & 3 != 0 || control & 0xc != 8 || control & 0x40 != 0 {
            return Count::fail(NonIp);
        }
        if control & 0x4000 != 0 || control & 0x300 == 0x300 {
            return Count::fail(UnsupportedLink);
        }
        source = mac == &p[10..16];
        destination = mac == &p[4..10];
        multicast = p[4] & 1 != 0;
        offset = 24;
        padding = 0;
        if control & 0x80 != 0 {
            if p.len() < offset + 2 {
                return Count::fail(Truncated);
            }
            if p[offset] & 0x80 != 0 {
                return Count::fail(UnsupportedLink);
            }
            offset += 2;
            if control & 0x8000 != 0 {
                offset += 4;
            }
        }
        if p.len() < offset + 8 {
            return Count::fail(Truncated);
        }
        if p[offset..offset + 5] != [0xaa, 0xaa, 3, 0, 0]
            || (p[offset + 5] != 0 && p[offset + 5] != 0xf8)
        {
            return Count::fail(UnsupportedLink);
        }
        ether = word(offset + 6);
        offset += 8;
    } else {
        return Count::fail(UnsupportedLink);
    }
    if (source && destination) || (!source && !destination && !multicast) {
        return Count::fail(UnknownDirection);
    }
    let (family, length);
    if ether == 0x0800 {
        family = 4;
        if p.len() < offset + 20 {
            return Count::fail(Truncated);
        }
        let ihl = u32::from(p[offset] & 15) * 4;
        if p[offset] >> 4 != 4 || ihl < 20 {
            return Count::fail(Malformed);
        }
        if p.len() < offset + ihl as usize {
            return Count::fail(Truncated);
        }
        length = word(offset + 2);
        if length < ihl {
            return Count::fail(Malformed);
        }
    } else if ether == 0x86dd {
        family = 6;
        if p.len() < offset + 40 {
            return Count::fail(Truncated);
        }
        if p[offset] >> 4 != 6 {
            return Count::fail(Malformed);
        }
        let payload = word(offset + 4);
        if payload == 0 && p[offset + 6] != 59 {
            return Count::fail(UnsupportedJumbogram);
        }
        length = payload + 40;
    } else {
        return Count::fail(
            if ether <= 1500 || [0x8864, 0x8847, 0x8848].contains(&ether) {
                UnsupportedLink
            } else {
                NonIp
            },
        );
    }
    if wire < offset as u32 + length || wire - offset as u32 > length.max(padding) + 4 {
        return Count::fail(OffloadSuspected);
    }
    Count {
        result: Accepted,
        family,
        upload: u8::from(source),
        ip_bytes: length,
        header_offset: offset as u32,
    }
}
