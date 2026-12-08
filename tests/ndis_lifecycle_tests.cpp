#include <windows.h>
#include <evntrace.h>
#include "pulsetrace/ndis_capture.hpp"
#include <iostream>
#include <stdexcept>
#include <string>
namespace {
struct Session {
    struct Buffer {EVENT_TRACE_PROPERTIES p{};wchar_t name[128]{};} buffer;
    std::wstring name;TRACEHANDLE handle{};
    explicit Session(std::wstring text):name(std::move(text)){}
    ULONG start(){auto& p=buffer.p;p.Wnode.BufferSize=sizeof(buffer);p.Wnode.Flags=WNODE_FLAG_TRACED_GUID;p.LogFileMode=EVENT_TRACE_REAL_TIME_MODE|EVENT_TRACE_NO_PER_PROCESSOR_BUFFERING;p.BufferSize=16;p.MinimumBuffers=2;p.MaximumBuffers=2;p.LoggerNameOffset=offsetof(Buffer,name);return StartTraceW(&handle,name.c_str(),&p);}
    ULONG query(){auto copy=buffer;copy.p.Wnode.BufferSize=sizeof(copy);copy.p.LoggerNameOffset=offsetof(Buffer,name);return ControlTraceW(0,name.c_str(),&copy.p,EVENT_TRACE_CONTROL_QUERY);}
    ~Session(){if(handle)ControlTraceW(0,name.c_str(),&buffer.p,EVENT_TRACE_CONTROL_STOP);}
};
struct Child {PROCESS_INFORMATION p{};~Child(){if(p.hThread)CloseHandle(p.hThread);if(p.hProcess)CloseHandle(p.hProcess);}};
}
int main(int argc,char** argv) {
    if(argc==3&&std::string(argv[1])=="--orphan") {
        Session session(L"PulseTrace.Ndis."+std::to_wstring(GetCurrentProcessId())+L"."+std::wstring(argv[2],argv[2]+std::char_traits<char>::length(argv[2])));
        const auto status=session.start();if(status)return status==ERROR_ACCESS_DENIED?77:1;
        session.handle=0;return 0; // Deliberately leave our provider-free fixture for the parent.
    }
    try {
        const auto generation=std::to_wstring(GetTickCount64());
        Session active(L"PulseTrace.Ndis."+std::to_wstring(GetCurrentProcessId())+L"."+generation);
        const auto code=active.start();if(code==ERROR_ACCESS_DENIED){std::cout<<"ETW session permission unavailable\n";return 77;}
        if(code)throw std::runtime_error("Create active fixture: "+std::to_string(code));
        wchar_t executable[32768]{};if(!GetModuleFileNameW(nullptr,executable,32768))throw std::runtime_error("Executable path");
        auto command=L"\""+std::wstring(executable)+L"\" --orphan "+generation;
        STARTUPINFOW startup{};startup.cb=sizeof(startup);Child child;
        if(!CreateProcessW(executable,command.data(),nullptr,nullptr,FALSE,CREATE_NO_WINDOW,nullptr,nullptr,&startup,&child.p))throw std::runtime_error("Create fixture child");
        // This cleanup guard names only the child session created by this test.
        Session orphan(L"PulseTrace.Ndis."+std::to_wstring(child.p.dwProcessId)+L"."+generation);orphan.handle=1;
        if(WaitForSingleObject(child.p.hProcess,10000)!=WAIT_OBJECT_0)throw std::runtime_error("Fixture child timeout");
        DWORD exit{};if(!GetExitCodeProcess(child.p.hProcess,&exit)||exit)throw std::runtime_error("Fixture child failed");
        if(orphan.query()!=ERROR_SUCCESS)throw std::runtime_error("Orphan fixture not present");
        Session unrelated(L"PulseTrace.Ndis."+std::to_wstring(child.p.dwProcessId)+L"."+generation+L"x");
        if(unrelated.start())throw std::runtime_error("Create unrelated fixture");
        pulsetrace::CaptureWindow gate;gate.start=pulsetrace::capture_clock();
        pulsetrace::NdisCapture capture(&gate);capture.configure(true,1,1,{});capture.configure(false,0,0,{});
        if(orphan.query()!=ERROR_WMI_INSTANCE_NOT_FOUND)throw std::runtime_error("Confirmed exited owner was not reclaimed");
        if(active.query()!=ERROR_SUCCESS)throw std::runtime_error("Live owner session was changed");
        if(unrelated.query()!=ERROR_SUCCESS)throw std::runtime_error("Nonmatching session was changed");
        std::cout<<"Native ETW reclaimed exited-owner fixture; live-owner and nonmatching sessions retained\n";return 0;
    } catch(const std::exception& error){std::cerr<<error.what()<<'\n';return 1;}
}
