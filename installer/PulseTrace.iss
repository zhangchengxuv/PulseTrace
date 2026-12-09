; Version comes only from CMake metadata. No user database is a [Files] entry.
#ifndef AppVersion
 #error AppVersion is required
#endif
#ifndef SetupAppId
 #define SetupAppId "{{A9F4B181-98CE-426B-AE31-7112540CB549}"
#endif
#ifndef CollectorId
 #define CollectorId "a9f4b18198ce426bae317112540cb549"
#endif
[Setup]
AppId={#SetupAppId}
AppName=InputFlux
AppVersion={#AppVersion}
AppVerName=InputFlux {#AppVersion}
AppPublisher=InputFlux Project
AppPublisherURL=https://github.com/zhangchengxuv/PulseTrace
DefaultDirName={code:DefaultInstallPath}
DefaultGroupName={param:GROUP|InputFlux}
PrivilegesRequired=admin
PrivilegesRequiredOverridesAllowed=dialog commandline
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupArchitecture=x64
OutputDir={#OutputDir}
OutputBaseFilename=InputFlux-Setup-v{#AppVersion}-x64
SetupIconFile={#SourceRoot}\assets\InputFlux.ico
UninstallDisplayIcon={app}\InputFlux.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=no
RestartApplications=no
UsePreviousAppDir=yes
DisableProgramGroupPage=yes
DisableWelcomePage=no
DisableDirPage=no
LanguageDetectionMethod=uilanguage
ShowLanguageDialog=yes
VersionInfoVersion={#BaseVersion}.0
VersionInfoProductVersion={#BaseVersion}.0
VersionInfoProductTextVersion={#AppVersion}
[Languages]
Name: english; MessagesFile: compiler:Default.isl
Name: chinesesimp; MessagesFile: compiler:Languages\ChineseSimplified.isl
[CustomMessages]
english.desktop=Create a desktop shortcut
chinesesimp.desktop=创建桌面快捷方式
english.importtask=Import portable history (optional)
chinesesimp.importtask=导入便携版历史数据（可选）
english.start=Start InputFlux
chinesesimp.start=启动 InputFlux
english.datapreview=Data directory: %1
chinesesimp.datapreview=数据目录：%1
english.fallback=Drive D is unavailable. The default uses your user application directory. You can choose another location.
chinesesimp.fallback=D 盘不可用，默认改用当前用户的应用目录。你仍可选择其他安装位置。
english.importtitle=Import existing data
chinesesimp.importtitle=导入已有数据
english.importsubtitle=Copy existing data safely. The original directory is preserved.
chinesesimp.importsubtitle=检测到旧数据时可安全复制，原目录会保留。
english.importdesc=Choose an old or portable data folder, or leave empty to keep current data. Existing destination data will not be overwritten or merged.
chinesesimp.importdesc=选择旧版或便携版的 data 文件夹；留空则保留当前数据。目标已有数据时不会覆盖或自动合并。
english.importlabel=Existing data directory (optional):
chinesesimp.importlabel=旧数据目录（可留空）：
english.choicetitle=Two data sets detected
chinesesimp.choicetitle=检测到两份数据
english.choicesub=Choose which data to use
chinesesimp.choicesub=请选择保留方式
english.choicedesc=Both the destination and old directory contain history. Neither data set will be deleted automatically.
chinesesimp.choicedesc=目标目录和旧目录均有历史数据。两份数据都不会自动删除。
english.keeptarget=Keep using the existing destination data
chinesesimp.keeptarget=继续使用目标目录现有数据
english.usesource=Use the old data (requires an empty destination)
chinesesimp.usesource=使用旧数据（需选择空的安装目录）
english.occupied=The destination already contains data. Choose an empty installation directory or keep the destination data. Databases will not be overwritten or merged.
chinesesimp.occupied=目标目录已有数据。请返回选择空的安装目录，或选择继续使用目标数据；不会覆盖或合并数据库。
english.patherror=The directory is not writable or does not support secure permissions. Choose another location, or explicitly run an elevated installation if required.
chinesesimp.patherror=安装目录不可写或不支持安全文件权限。请选择其他目录；若需提升权限，请退出并明确选择管理员安装。
english.identityerror=The original signed-in user could not be identified. Installation stopped to avoid granting data access to the wrong account.
chinesesimp.identityerror=无法确定最初登录用户，已停止安装，以免把数据权限授予错误账户。
english.closeerror=Fully exit InputFlux (or previous PulseTrace) from its tray menu, resolve save errors, and retry. The installer will not force-terminate it.
chinesesimp.closeerror=请从系统托盘完全退出 InputFlux（或旧版 PulseTrace），解决保存错误后重试。安装器不会强制结束进程。
english.backuperror=A consistent backup could not be created. Upgrade has not started; existing data is unchanged.
chinesesimp.backuperror=无法创建一致性备份，升级未开始，原有数据保持不变。
english.importerror=Data copy or validation failed. Original data is preserved. Check destination diagnostics and retry with a new empty directory.
chinesesimp.importerror=数据复制或验证失败。旧数据保留；请查看目标目录诊断并使用新的空目录重试。
english.permissionerror=Could not secure program/data permissions. Choose another installation directory. Parent Program Files permissions are never modified.
chinesesimp.permissionerror=无法安全设置程序或数据目录权限，请选择其他安装目录。不会修改上级 Program Files 的权限。
english.runtime=Microsoft Edge WebView2 Runtime is required. Install the Evergreen Runtime from Microsoft and reopen the app. It is not installed automatically.
chinesesimp.runtime=需要 Microsoft Edge WebView2 Runtime。请从微软官网下载 Evergreen Runtime 后重新打开应用。安装器不会自动安装运行时。
english.uninstallerror=Fully exit InputFlux from its tray menu and retry. Historical data was not deleted.
chinesesimp.uninstallerror=请从托盘完全退出 InputFlux 后重试。历史数据未删除。
english.readydata=Data is stored at: %1. Uninstall keeps history by default.
chinesesimp.readydata=数据保存在：%1。卸载默认保留历史。
english.collectorerror=Could not install, stop or remove the network collector. Retry with administrator installation. The main window runs with normal user permissions.
chinesesimp.collectorerror=无法安装、停止或移除网络采集组件。请使用管理员安装重试；主界面仍以普通用户权限运行。
english.collectorready=Network collection: authorize a background component once during installation. The main window runs with normal user permissions.
chinesesimp.collectorready=网络采集：安装时一次授权后台组件，主界面保持普通用户权限。
english.collectorlimited=Current-user installation omits the background component. Windows may deny protocol and per-process network collection.
chinesesimp.collectorlimited=当前用户安装不包含后台组件，Windows 可能拒绝协议和进程流量采集。
[Tasks]
Name: desktopicon; Description: "{cm:desktop}"; Flags: unchecked
Name: portableimport; Description: "{cm:importtask}"; Flags: unchecked
[Files]
Source: "{#StageDir}\InputFluxCollector.exe"; DestDir: "{commonpf64}\InputFlux Collector\{#CollectorId}"; Flags: ignoreversion; Check: IsAdminInstallMode
Source: "{#StageDir}\InputFlux.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\InputFluxMaintenance.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\WebView2Loader.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\web\desktop\*"; DestDir: "{app}\web\desktop"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#StageDir}\licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion recursesubdirs
Source: "{#StageDir}\docs\*"; DestDir: "{app}\docs"; Flags: ignoreversion recursesubdirs
Source: "{#StageDir}\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\THIRD-PARTY-NOTICES.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[InstallDelete]
Type: files; Name: "{app}\PulseTrace.exe"
Type: files; Name: "{app}\PulseTraceMaintenance.exe"
Type: files; Name: "{app}\PulseTraceWidget.exe"
Type: files; Name: "{app}\web\desktop\widget-view.js"
Type: files; Name: "{group}\PulseTrace.lnk"
Type: files; Name: "{userdesktop}\PulseTrace.lnk"

[Icons]
Name: "{group}\InputFlux"; Filename: "{app}\InputFlux.exe"
Name: "{userdesktop}\InputFlux"; Filename: "{app}\InputFlux.exe"; Tasks: desktopicon
[Run]
Filename: "{app}\InputFlux.exe"; Description: "{cm:start}"; Flags: nowait postinstall skipifsilent runasoriginaluser
[UninstallDelete]
Type: files; Name: "{app}\installed.ini"
[Code]
var ImportPage: TInputQueryWizardPage;
    ChoicePage: TInputOptionWizardPage;
    DataPreview: TNewStaticText;
    DataPath, BackupPath, OriginalSID, AutoImportSource: String;
    PreparedApp, UnlockedApp: String;
    MaintenanceReady, PermissionsUnlocked, WizardReady: Boolean;

function Quote(const S: String): String;
begin Result := '"' + S + '"'; end;

function CollectorExecutable: String;
begin Result := ExpandConstant('{commonpf64}\InputFlux Collector\{#CollectorId}\InputFluxCollector.exe'); end;

function LegacyCollectorExecutable: String;
begin Result := ExpandConstant('{commonpf64}\PulseTrace Collector\{#CollectorId}\PulseTraceCollector.exe'); end;

function CollectorCommand(const Operation, Owner: String): Boolean;
var ExitCode: Integer;
begin
 Result := Exec(CollectorExecutable, Operation + ' {#CollectorId} ' + Quote(Owner), '', SW_HIDE, ewWaitUntilTerminated, ExitCode) and (ExitCode = 0);
end;

procedure RemoveLegacyCollector(const Owner: String);
var ExitCode: Integer; LegacyExe, LegacyDir: String;
begin
 LegacyExe := LegacyCollectorExecutable;
 if FileExists(LegacyExe) then begin
  Exec(LegacyExe, '--remove {#CollectorId} ' + Quote(Owner), '', SW_HIDE, ewWaitUntilTerminated, ExitCode);
  DeleteFile(LegacyExe);
  LegacyDir := ExtractFileDir(LegacyExe);
  RemoveDir(LegacyDir);
  RemoveDir(ExtractFileDir(LegacyDir));
 end;
end;

function ReadInstallIni(const Key, IniPath: String): String;
begin
 Result := GetIniString('InputFlux', Key, '', IniPath);
 if Result = '' then Result := GetIniString('PulseTrace', Key, '', IniPath);
end;

function UpdateReadyMemo(Space, NewLine, MemoUserInfoInfo, MemoDirInfo, MemoTypeInfo, MemoComponentsInfo, MemoGroupInfo, MemoTasksInfo: String): String;
begin
 Result := MemoDirInfo + NewLine + MemoTasksInfo + NewLine + NewLine;
 if IsAdminInstallMode then Result := Result + CustomMessage('collectorready')
 else Result := Result + CustomMessage('collectorlimited');
end;

function HasOption(Name: String): Boolean;
var I: Integer;
begin
 Result := False;
 for I := 1 to ParamCount do if CompareText(ParamStr(I), '/' + Name) = 0 then Result := True;
end;
function DefaultInstallPath(Param: String): String;
begin
  { Used before InitializeWizard: never read WizardForm, WizardDirValue or app. }
  if DirExists('D:\') then Result := 'D:\Program Files (x86)\InputFlux'
  else Result := ExpandConstant('{localappdata}\Programs\InputFlux');
end;

function SelectedInstallPath: String;
begin
  if not WizardReady then RaiseException('Installation directory requested before wizard initialization');
  Result := WizardDirValue;
end;

function DataDirectoryFor(const InstallPath: String): String;
begin Result := AddBackslash(InstallPath) + 'data'; end;

function DetectLegacySource(const InstallPath: String): String;
var Existing: String;
begin
  Result := '';
  Existing := ReadInstallIni('DataDirectory', AddBackslash(InstallPath)+'installed.ini');
  if (Existing <> '') and (CompareText(Existing, DataDirectoryFor(InstallPath)) <> 0) and FileExists(AddBackslash(Existing)+'monitor.db') then Result := Existing;
  if (Result = '') and not HasOption('NOLEGACYDETECT') then begin
    if (CompareText('D:\Program Files (x86)\PulseTrace\data', DataDirectoryFor(InstallPath)) <> 0) and FileExists('D:\Program Files (x86)\PulseTrace\data\monitor.db') then Result := 'D:\Program Files (x86)\PulseTrace\data'
    else if (CompareText(ExpandConstant('{localappdata}\Programs\PulseTrace\data'), DataDirectoryFor(InstallPath)) <> 0) and FileExists(ExpandConstant('{localappdata}\Programs\PulseTrace\data\monitor.db')) then Result := ExpandConstant('{localappdata}\Programs\PulseTrace\data')
    else if FileExists(ExpandConstant('{localappdata}\PulseTrace\data\monitor.db')) then Result := ExpandConstant('{localappdata}\PulseTrace\data');
  end;
end;

procedure RefreshImportSource;
var Detected: String;
begin
  Detected := DetectLegacySource(SelectedInstallPath);
  { Recompute automatic detection after Back/reselection; preserve explicit imports. }
  if (ImportPage.Values[0] = '') or (ImportPage.Values[0] = AutoImportSource) then ImportPage.Values[0] := Detected;
  AutoImportSource := Detected;
end;

procedure ExtractMaintenance;
begin
  if MaintenanceReady then Exit;
  ExtractTemporaryFile('InputFluxMaintenance.exe');
  MaintenanceReady := True;
end;

function Maintain(const Args: String): Boolean;
var ExitCode: Integer;
begin
  ExtractMaintenance;
  Result := Exec(ExpandConstant('{tmp}\InputFluxMaintenance.exe'), Args, '', SW_HIDE, ewWaitUntilTerminated, ExitCode) and (ExitCode = 0);
end;

function RestorePermissions: Boolean;
begin
  Result := True;
  if not PermissionsUnlocked then Exit;
  { Cancellation may happen before app is initialized, or after the path changed. }
  Result := Maintain('--permissions ' + Quote(UnlockedApp) + ' ' + Quote(OriginalSID) + ' seal');
  if Result then begin PermissionsUnlocked := False; UnlockedApp := ''; end;
end;

procedure DirChanged(Sender: TObject);
begin
  if not WizardReady then Exit;
  DataPreview.Caption := FmtMessage(CustomMessage('datapreview'), [DataDirectoryFor(SelectedInstallPath)]);
  RefreshImportSource;
end;

procedure InitializeWizard;
begin
  DataPreview := TNewStaticText.Create(WizardForm); DataPreview.Parent := WizardForm.SelectDirPage;
  DataPreview.Left := WizardForm.DirEdit.Left; DataPreview.Top := WizardForm.DirEdit.Top + WizardForm.DirEdit.Height + ScaleY(12);
  DataPreview.Width := WizardForm.DirEdit.Width; DataPreview.Height := ScaleY(48); DataPreview.WordWrap := True;
  ImportPage := CreateInputQueryPage(wpSelectTasks, CustomMessage('importtitle'), CustomMessage('importsubtitle'), CustomMessage('importdesc'));
  ImportPage.Add(CustomMessage('importlabel'), False);
  ImportPage.Values[0] := ExpandConstant('{param:PORTABLESOURCE|}');
  ChoicePage := CreateInputOptionPage(ImportPage.ID, CustomMessage('choicetitle'), CustomMessage('choicesub'), CustomMessage('choicedesc'), True, False);
  ChoicePage.Add(CustomMessage('keeptarget')); ChoicePage.Add(CustomMessage('usesource')); ChoicePage.SelectedValueIndex := 0;
  WizardReady := True;
  WizardForm.DirEdit.OnChange := @DirChanged; DirChanged(nil);
  if not DirExists('D:\') and not WizardSilent then MsgBox(CustomMessage('fallback'), mbInformation, MB_OK);
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if CurPageID = wpSelectDir then DirChanged(nil);
  if CurPageID = ImportPage.ID then RefreshImportSource;
end;

function ShouldSkipPage(PageID: Integer): Boolean;
begin
  Result := False;
  { Also called for Welcome, before app is initialized. Do no path work there. }
  if not WizardReady then Exit;
  if (PageID <> ImportPage.ID) and (PageID <> ChoicePage.ID) then Exit;
  RefreshImportSource;
  if PageID = ImportPage.ID then Result := (ImportPage.Values[0] = '') and not WizardIsTaskSelected('portableimport');
  if PageID = ChoicePage.ID then Result := not FileExists(AddBackslash(DataDirectoryFor(SelectedInstallPath))+'monitor.db') or not FileExists(AddBackslash(ImportPage.Values[0])+'monitor.db') or (CompareText(ImportPage.Values[0], DataDirectoryFor(SelectedInstallPath)) = 0);
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if CurPageID = wpSelectDir then begin
    Result := Maintain('--check-install-path ' + Quote(SelectedInstallPath));
    if not Result then MsgBox(CustomMessage('patherror'), mbError, MB_OK);
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var ExitCode: Integer; Source, SIDFile, Existing, Owner: String; SIDBytes: AnsiString;
begin
  Result := '';
  if not RestorePermissions then begin Result := CustomMessage('permissionerror'); Exit; end;
  PreparedApp := SelectedInstallPath; DataPath := DataDirectoryFor(PreparedApp); BackupPath := '';
  if not Maintain('--check-install-path ' + Quote(PreparedApp)) then begin Result := CustomMessage('patherror'); Exit; end;
  ExtractMaintenance; SIDFile := ExpandConstant('{tmp}\original-user.sid');
  if not ExecAsOriginalUser(ExpandConstant('{tmp}\InputFluxMaintenance.exe'), '--write-user-sid ' + Quote(SIDFile), '', SW_HIDE, ewWaitUntilTerminated, ExitCode) or (ExitCode <> 0) or not LoadStringFromFile(SIDFile, SIDBytes) then begin Result := CustomMessage('identityerror'); Exit; end;
  OriginalSID := Trim(String(SIDBytes));
  Owner := ReadInstallIni('OwnerSID', AddBackslash(PreparedApp)+'installed.ini');
  if (Owner <> '') and (Owner <> OriginalSID) then begin Result := CustomMessage('identityerror'); Exit; end;
  if (ReadInstallIni('CollectorId', AddBackslash(PreparedApp)+'installed.ini') <> '') and not IsAdminInstallMode then begin Result := CustomMessage('collectorerror'); Exit; end;
  if FileExists(AddBackslash(PreparedApp)+'InputFlux.exe') or FileExists(AddBackslash(PreparedApp)+'PulseTrace.exe') then begin
    if FileExists(AddBackslash(PreparedApp)+'InputFlux.exe') and not Maintain('--close ' + Quote(AddBackslash(PreparedApp)+'InputFlux.exe')) then begin Result := CustomMessage('closeerror'); Exit; end;
    if FileExists(AddBackslash(PreparedApp)+'PulseTrace.exe') and not Maintain('--close ' + Quote(AddBackslash(PreparedApp)+'PulseTrace.exe')) then begin Result := CustomMessage('closeerror'); Exit; end;
    if not Maintain('--permissions ' + Quote(PreparedApp) + ' ' + Quote(OriginalSID) + ' unlock') then begin Result := CustomMessage('permissionerror'); Exit; end;
    PermissionsUnlocked := True; UnlockedApp := PreparedApp;
  end;
  Source := ImportPage.Values[0];
  Existing := ReadInstallIni('DataDirectory', AddBackslash(PreparedApp)+'installed.ini');
  if (Source = '') and (Existing <> '') and (CompareText(Existing,DataPath) <> 0) then Source := Existing;
  if (Source <> '') and (CompareText(Source,DataPath) <> 0) and FileExists(AddBackslash(Source)+'monitor.db') then begin
    if FileExists(AddBackslash(DataPath)+'monitor.db') then begin
      if ChoicePage.SelectedValueIndex = 0 then Source := ''
      else begin Result := CustomMessage('occupied'); Exit; end;
    end;
    if Source <> '' then begin
      if not Maintain('--quiesce-data ' + Quote(Source)) then begin Result := CustomMessage('closeerror'); Exit; end;
      BackupPath := AddBackslash(Source)+'backups\pre-transfer-'+GetDateTimeString('yyyymmdd-hhnnss-zzz','-',':');
      if not Maintain('--backup ' + Quote(Source) + ' ' + Quote(BackupPath)) then begin Result := CustomMessage('backuperror'); Exit; end;
      if not Maintain('--import ' + Quote(Source) + ' ' + Quote(DataPath)) then begin Result := CustomMessage('importerror'); Exit; end;
    end;
  end;
  if FileExists(AddBackslash(DataPath)+'monitor.db') then begin
    BackupPath := AddBackslash(DataPath)+'backups\upgrade-'+GetDateTimeString('yyyymmdd-hhnnss-zzz','-',':');
    if not Maintain('--backup ' + Quote(DataPath) + ' ' + Quote(BackupPath)) then begin Result := CustomMessage('backuperror'); Exit; end;
  end;
  if IsAdminInstallMode then begin
    RemoveLegacyCollector(OriginalSID);
    if FileExists(CollectorExecutable) then
      if not CollectorCommand('--stop', OriginalSID) then begin Result := CustomMessage('collectorerror'); Exit; end;
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var ExitCode: Integer; InitialLanguage: String;
begin
 if CurStep = ssPostInstall then begin
  if not ForceDirectories(DataPath) then RaiseException(CustomMessage('patherror'));
  SetIniString('InputFlux','DataDirectory',DataPath,AddBackslash(PreparedApp)+'installed.ini');
  SetIniString('InputFlux','OwnerSID',OriginalSID,AddBackslash(PreparedApp)+'installed.ini');
  SetIniString('InputFlux','LayoutVersion','2',AddBackslash(PreparedApp)+'installed.ini');
  if ActiveLanguage = 'chinesesimp' then InitialLanguage := 'zh-CN' else InitialLanguage := 'en-US';
  if not FileExists(AddBackslash(DataPath)+'config.json') then SaveStringToFile(AddBackslash(DataPath)+'config.json','{"language":"'+InitialLanguage+'"}',False);
  if BackupPath <> '' then SetIniString('InputFlux','UpgradeBackup',BackupPath,AddBackslash(PreparedApp)+'installed.ini');
  if not Maintain('--permissions ' + Quote(PreparedApp) + ' ' + Quote(OriginalSID) + ' seal') then RaiseException(CustomMessage('permissionerror'));
  if not Maintain('--existing-autostart ' + Quote(PreparedApp) + ' ' + Quote(OriginalSID) + ' migrate') then RaiseException(CustomMessage('identityerror'));
  PermissionsUnlocked := False; UnlockedApp := '';
  if IsAdminInstallMode then begin
    if not CollectorCommand('--install', OriginalSID) then begin
      CollectorCommand('--remove', OriginalSID);
      RaiseException(CustomMessage('collectorerror'));
    end;
    SetIniString('InputFlux','CollectorId','{#CollectorId}',AddBackslash(PreparedApp)+'installed.ini');
  end;
  if not Exec(AddBackslash(PreparedApp)+'InputFluxMaintenance.exe','--runtime-check','',SW_HIDE,ewWaitUntilTerminated,ExitCode) or (ExitCode <> 0) then if not WizardSilent then MsgBox(CustomMessage('runtime')+#13#10+'https://developer.microsoft.com/microsoft-edge/webview2/',mbInformation,MB_OK);
 end;
end;

procedure DeinitializeSetup;
begin
 if not RestorePermissions then Log('Could not restore installation permissions during setup cleanup');
end;

function InitializeUninstall: Boolean;
var ExitCode: Integer; Owner: String;
begin
 Result := Exec(ExpandConstant('{app}\InputFluxMaintenance.exe'),'--close '+Quote(ExpandConstant('{app}\InputFlux.exe')),'',SW_HIDE,ewWaitUntilTerminated,ExitCode) and (ExitCode=0);
 if not Result then begin MsgBox(CustomMessage('uninstallerror'),mbError,MB_OK); Exit; end;
 Owner := ReadInstallIni('OwnerSID',ExpandConstant('{app}\installed.ini'));
 if ReadInstallIni('CollectorId',ExpandConstant('{app}\installed.ini')) <> '' then begin
   RemoveLegacyCollector(Owner);
   Result := (Owner <> '') and CollectorCommand('--remove', Owner);
   if not Result then begin MsgBox(CustomMessage('collectorerror'),mbError,MB_OK); Exit; end;
 end;
 if Owner <> '' then Result := Exec(ExpandConstant('{app}\InputFluxMaintenance.exe'),'--permissions '+Quote(ExpandConstant('{app}'))+' '+Quote(Owner)+' unlock','',SW_HIDE,ewWaitUntilTerminated,ExitCode) and (ExitCode=0);
 if not Result then begin MsgBox(CustomMessage('permissionerror'),mbError,MB_OK); Exit; end;
 if Owner <> '' then Result := Exec(ExpandConstant('{app}\InputFluxMaintenance.exe'),'--existing-autostart '+Quote(ExpandConstant('{app}'))+' '+Quote(Owner)+' remove','',SW_HIDE,ewWaitUntilTerminated,ExitCode) and (ExitCode=0);
end;
