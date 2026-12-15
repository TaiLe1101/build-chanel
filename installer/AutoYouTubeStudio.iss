; Auto YouTube Studio - Inno Setup 6 Script
; Build command: iscc.exe /DMyAppVersion=0.1.0 installer\AutoYouTubeStudio.iss
; Prerequisites: Run installer\build-release.ps1 (or Build-TYoutube-Installer.bat) first to stage dist\AutoYouTubeStudio-Setup\

#define MyAppName "Auto YouTube Studio"
#ifndef MyAppVersion
  #define MyAppVersion "0.1.0"
#endif
#define MyAppPublisher "Auto YouTube Studio"
#define MyAppExeName "auto-youtube-studio.exe"
#define StageDir "..\dist\AutoYouTubeStudio-Setup"

[Setup]
AppId={{9F8B4C2D-6E1A-4A7B-B3C5-8D2E1F0A9C4E}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher={#MyAppPublisher}
DefaultDirName={localappdata}\AutoYouTubeStudio
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=TYoutube-Installer-V{#MyAppVersion}
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=..\assets\icons\build_channel.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName={#MyAppName}

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Tạo biểu tượng trên Desktop (Create Desktop shortcut)"; GroupDescription: "Tùy chọn bổ sung:"

[Files]
; Core executable
Source: "{#StageDir}\app\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
; Remotion 16:9 template (clean source without node_modules)
Source: "{#StageDir}\app\remotion-template\*"; DestDir: "{app}\remotion-template"; Flags: ignoreversion recursesubdirs createallsubdirs
; Embedded headless CIT Voice Studio source (clean without .venv)
Source: "{#StageDir}\app\cit-voice\*"; DestDir: "{app}\cit-voice"; Flags: ignoreversion recursesubdirs createallsubdirs
; Installer / Uninstaller PowerShell helpers & README
Source: "{#StageDir}\install.ps1"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\uninstall.ps1"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\Uninstall-AutoYouTubeStudio.bat"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\README-INSTALL.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; WorkingDir: "{app}"; IconFilename: "{app}\{#MyAppExeName}"
Name: "{group}\Gỡ cài đặt {#MyAppName}"; Filename: "{uninstallexe}"
Name: "{userdesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; WorkingDir: "{app}"; IconFilename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
; Post-install: install Node.js LTS, FFmpeg, Antigravity CLI (agy), Remotion + Chromium, and embedded CIT Voice .venv
Filename: "powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -File ""{app}\install.ps1"" -InstallDir ""{app}"" -NoLaunch -Quiet"; StatusMsg: "Đang cài đặt Node.js, FFmpeg, agy CLI, Remotion & CIT Voice chạy ngầm (vui lòng đợi vài phút)..."; Flags: waituntilterminated
; Offer to launch Auto YouTube Studio after setup finishes
Filename: "{app}\{#MyAppExeName}"; WorkingDir: "{app}"; Description: "Mở {#MyAppName} ngay bây giờ (Chỉ cần đăng nhập agy & kết nối YouTube/TikTok)"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
; Remove generated runtime dependencies on uninstall while preserving user data\ and output\
Type: filesandordirs; Name: "{app}\remotion-template\node_modules"
Type: filesandordirs; Name: "{app}\remotion-template\.remotion"
Type: filesandordirs; Name: "{app}\remotion-template\out"
Type: filesandordirs; Name: "{app}\cit-voice\.venv"
Type: filesandordirs; Name: "{app}\cit-voice"
Type: filesandordirs; Name: "{app}\tools"
