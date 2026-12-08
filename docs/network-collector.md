# Windows 后台网络采集组件

开发构建增加独立的 Rust `PulseTraceCollector.exe`，用于需要系统权限的 NDIS IPv4／IPv6 观测和 Windows 进程流量排行。整个项目的 Rust 重构和正式 Release 仍在进行；已发布版本不会因源码更新自动获得此组件。

安装器默认请求一次 Windows 授权，将组件放到系统解析的 `Program Files\PulseTrace Collector\<安装 ID>`，以独立 Windows 服务运行。主界面仍用普通用户权限启动，既有登录计划任务在升级时降为普通权限，保留任务参数及启用／禁用状态。程序目录和数据目录继续遵循原有布局；不会修改整个 Program Files 的权限。

也可显式选择当前用户安装，此方式不安装服务；便携运行同样不会自动安装。缺少 Windows ETW 权限时，接口总流量仍可读取，协议或进程采集可能显示权限错误。已有带组件的安装需要以管理员安装方式升级，避免遗留不匹配的后台组件。

安装完成后仍需手动开启总监测开关及所需来源。组件仅在经过身份验证的客户端启用相应来源期间采集；没有客户端时不启动 ETW。禁用、暂停、锁屏和退出沿用即时截止门控；断线会关闭采集门控并停止对应 ETW 会话，短时间重连保留上下文。Windows 服务本身可继续待命。

网络页可查看软件的上传／下载／总量并排序、筛选和搜索。同一 EXE 的多个进程合并显示。原生进程来源仅返回安装所属 Windows 用户、当前会话且能够核实进程创建／退出时间的记录；其他用户、其他会话或无法验证的进程会被排除。系统服务或共享宿主的所有流量不能都当作某一个用户软件的完整用量。

组件不接收任意文件路径、程序命令、SQL、进程句柄或 provider ID。命名管道只接受本机客户端，由 Windows 令牌核对用户和会话；主程序将管道服务端 PID 与 SCM 当前服务 PID 对照后才接受映射。共享映射仅包含固定大小的整数门控。组件程序和专用父目录由 Administrators 持有，普通用户只有读取／执行权限。

服务重连使用批次确认避免重加进程差量；服务重启后，主程序保留已收到的协议计数并标记观测缺口。服务停止或不可用不会用零值替代未知速率，也不会阻止普通接口总量持久化。组件重启前尚未交接的事件仍可能丢失，不估算补齐。

升级会先安全关闭本安装的界面、停止对应服务，再更新组件；卸载先停用并删除本安装服务及组件，保留用户统计数据。不同安装 ID 对应不同服务、管道和组件目录。不会修改 Clash／Mihomo 的现有配置、代理、TUN、路由、DNS 或防火墙。

`StartTraceW:5` 或 `enable_status=5` 表示 Windows 拒绝了相应 ETW 操作。新组件通过独立服务承担该操作，主界面不需要以管理员身份常驻；组织策略、provider 权限或系统限制仍可能导致采集失败。请使用包含组件的新安装器修复安装；普通源码提交不等于已安装或已发布修复。

开发验证命令：`tools/test-collector.ps1 -InstallerPath <隔离安装器> -AppId <独立 AppId> -BuildDirectory build\rust-release`。从普通权限 PowerShell 运行，只提升测试安装工作进程。测试拒绝生产 AppId，检查组件不可写、真实普通权限进程／协议采集、升级、卸载和数据保留。回环流量验证仅确认来源和双向可观测性，不替代独立抓包精度、所有网卡／代理组合或长期运行验收。原始证据仅留在忽略的 build 目录。

Windows 权限依据：[StartTraceW](https://learn.microsoft.com/en-us/windows/win32/api/evntrace/nf-evntrace-starttracew)、[EnableTraceEx2](https://learn.microsoft.com/en-us/windows/win32/api/evntrace/nf-evntrace-enabletraceex2)、[命名管道访问权限](https://learn.microsoft.com/en-us/windows/win32/ipc/named-pipe-security-and-access-rights)。
