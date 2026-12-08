#pragma once
// Counter oracle clock/control stubs. The replay never starts a real session.
namespace pulsetrace_ndis_reference::fixture {
inline ULONGLONG tick{};
inline ULONGLONG GetTickCount64(){return tick;}
inline void GetSystemTimeAsFileTime(FILETIME* out){out->dwLowDateTime=1;out->dwHighDateTime=0;}
inline ULONG ControlTraceW(TRACEHANDLE,const wchar_t*,EVENT_TRACE_PROPERTIES*,ULONG){return ERROR_SUCCESS;}
}
