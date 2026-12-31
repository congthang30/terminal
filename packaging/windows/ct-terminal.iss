[Setup]
AppId={{7D1F4F74-2C8A-4D7E-9B61-9B189D16D41B}
AppName=CT Terminal
AppVersion=__APP_VERSION__
AppPublisher=Cong Thang IT
AppPublisherURL=https://github.com/congthang/ct-terminal
DefaultDirName={autopf}\CT Terminal
DefaultGroupName=CT Terminal
DisableProgramGroupPage=yes
OutputDir=__DIST_DIR__
OutputBaseFilename=ct-terminal-__APP_VERSION__-windows-__ARCH__-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop shortcut"; GroupDescription: "Additional icons:"; Flags: unchecked

[Files]
Source: "__BIN_PATH__"; DestDir: "{app}"; DestName: "ct-terminal.exe"; Flags: ignoreversion
Source: "__RUNTIME_BIN_PATH__"; DestDir: "{app}"; DestName: "ct-runtime.exe"; Flags: ignoreversion
Source: "__MCP_BIN_PATH__"; DestDir: "{app}"; DestName: "ct-context-mcp.exe"; Flags: ignoreversion

[Icons]
Name: "{group}\CT Terminal"; Filename: "{app}\ct-terminal.exe"
Name: "{autodesktop}\CT Terminal"; Filename: "{app}\ct-terminal.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\ct-terminal.exe"; Description: "Launch CT Terminal"; Flags: nowait postinstall skipifsilent
