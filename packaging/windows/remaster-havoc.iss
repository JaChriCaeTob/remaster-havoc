; Remaster Havoc — Inno Setup 6 Installer Script
; Installs cleanly over an already-installed copy of Rayman 3: Hoodlum Havoc.
; Never bundles or modifies original game archives (Gamedatabin / videos).

#define MyAppName      "Rayman 3: Remaster Havoc"
#define MyAppFileName  "Rayman 3 - Remaster Havoc"
#define MyAppShortName "Remaster Havoc"
#ifndef MyAppVersion
  #define MyAppVersion "1.16.0"
#endif
#define MyAppExeName   "remaster-havoc.exe"
#define StageDir       "..\..\dist\windows-stage"

[Setup]
AppId={{8C4D5E71-3F9A-4B2E-9D1C-6A7B8C9D0E1F}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher=Remaster Havoc Community
SetupIconFile=..\..\crates\remaster-havoc\assets\icon.ico
DefaultDirName={code:GetDefaultRayman3Dir}
DefaultGroupName={#MyAppFileName}
UsePreviousGroup=no
DisableProgramGroupPage=yes
DisableDirPage=no
DirExistsWarning=no
AppendDefaultDirName=no
UsePreviousAppDir=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir=..\..\dist
OutputBaseFilename=RemasterHavoc-Setup-{#MyAppVersion}
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
UninstallFilesDir={app}\RemasterHavocUninstall
UninstallDisplayName={#MyAppName}
UninstallDisplayIcon={app}\{#MyAppExeName}

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Messages]
SelectDirLabel3=Setup will install {#MyAppShortName} directly into your existing Rayman 3: Hoodlum Havoc folder. Original game files will not be modified or deleted.
SelectDirBrowseLabel=Select your pre-installed Rayman 3 folder (containing Gamedatabin), then click Next.

[Tasks]
Name: "desktopicon"; Description: "Create a &Desktop shortcut"; GroupDescription: "Shortcuts:"
Name: "startmenuicon"; Description: "Create a &Start Menu shortcut"; GroupDescription: "Shortcuts:"
Name: "replacelauncher"; Description: "Launch {#MyAppShortName} when starting Rayman3.exe (backs up original to Rayman3_Original.exe)"; GroupDescription: "Optional launcher integration:"; Flags: unchecked

[Files]
Source: "{#StageDir}\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\README.txt"; DestDir: "{app}"; DestName: "REMASTER_HAVOC_README.txt"; Flags: ignoreversion
Source: "{#StageDir}\THIRD_PARTY_LICENSES.txt"; DestDir: "{app}"; DestName: "REMASTER_HAVOC_LICENSES.txt"; Flags: ignoreversion
; Optional bundled rework pack and NGX runtime if present during packaging
Source: "{#StageDir}\rework\*"; DestDir: "{app}\rework"; Flags: ignoreversion recursesubdirs createallsubdirs skipifsourcedoesntexist
Source: "{#StageDir}\ngx\*"; DestDir: "{app}\ngx"; Flags: ignoreversion recursesubdirs createallsubdirs skipifsourcedoesntexist

[Icons]
Name: "{autodesktop}\{#MyAppFileName}"; Filename: "{app}\{#MyAppExeName}"; WorkingDir: "{app}"; Comment: "{#MyAppName}"; Tasks: desktopicon
Name: "{group}\{#MyAppFileName}"; Filename: "{app}\{#MyAppExeName}"; WorkingDir: "{app}"; Comment: "{#MyAppName}"; Tasks: startmenuicon
Name: "{group}\Uninstall {#MyAppShortName}"; Filename: "{uninstallexe}"; Tasks: startmenuicon

[Run]
Filename: "{app}\{#MyAppExeName}"; WorkingDir: "{app}"; Description: "Launch {#MyAppName}"; Flags: nowait postinstall skipifsilent

[Code]
function HasValidGameData(const DataDir: string): Boolean;
begin
  Result :=
    FileExists(AddBackslash(DataDir) + 'fix.lvl') and
    FileExists(AddBackslash(DataDir) + 'tex32_1.cnt') and
    FileExists(AddBackslash(DataDir) + 'tex32_2.cnt') and
    FileExists(AddBackslash(DataDir) + 'vignette.cnt');
end;

function IsValidRayman3Root(const Dir: string): Boolean;
begin
  Result := HasValidGameData(AddBackslash(Dir) + 'Gamedatabin');
end;

function SanitizeDirPath(const RawDir: string): string;
var
  S: string;
begin
  S := Trim(RemoveQuotes(Trim(RawDir)));
  StringChangeEx(S, '/', '\', True);
  Result := RemoveBackslashUnlessRoot(S);
end;

function TryReadRegDir(RootKey: Integer; const SubKey, ValueName: string; var OutDir: string): Boolean;
begin
  Result := False;
  if (RootKey = HKLM64) and (not IsWin64) then
    Exit;
  if RegQueryStringValue(RootKey, SubKey, ValueName, OutDir) then
  begin
    OutDir := SanitizeDirPath(OutDir);
    if (OutDir <> '') and IsValidRayman3Root(OutDir) then
      Result := True;
  end;
end;

function GetDefaultRayman3Dir(Param: string): string;
var
  Candidate: string;
  Candidates: array[0..9] of string;
  I: Integer;
begin
  // 1. Check standard Windows registry entries (GOG, Retail / Ubisoft)
  if TryReadRegDir(HKLM32, 'SOFTWARE\GOG.com\Games\1207658930', 'path', Candidate) or
     TryReadRegDir(HKLM64, 'SOFTWARE\GOG.com\Games\1207658930', 'path', Candidate) or
     TryReadRegDir(HKCU,   'SOFTWARE\GOG.com\Games\1207658930', 'path', Candidate) or
     TryReadRegDir(HKLM32, 'SOFTWARE\GOG.com\Games\1207659132', 'path', Candidate) or
     TryReadRegDir(HKLM64, 'SOFTWARE\GOG.com\Games\1207659132', 'path', Candidate) or
     TryReadRegDir(HKCU,   'SOFTWARE\GOG.com\Games\1207659132', 'path', Candidate) or
     TryReadRegDir(HKLM32, 'SOFTWARE\Ubi Soft\Rayman 3', 'InstallDir', Candidate) then
  begin
    Result := Candidate;
    Exit;
  end;

  // 2. Check common storefront install directories
  Candidates[0] := 'C:\GOG Games\Rayman 3';
  Candidates[1] := ExpandConstant('{pf32}\GOG Galaxy\Games\Rayman 3');
  Candidates[2] := ExpandConstant('{pf32}\Ubisoft\Ubisoft Game Launcher\games\Rayman 3 Hoodlum Havoc');
  Candidates[3] := ExpandConstant('{pf32}\Ubisoft\Ubisoft Game Launcher\games\Rayman 3');
  Candidates[4] := ExpandConstant('{pf32}\Ubi Soft\Rayman3');
  Candidates[5] := ExpandConstant('{pf32}\Steam\steamapps\common\Rayman 3');
  Candidates[6] := 'D:\GOG Games\Rayman 3';
  Candidates[7] := 'D:\Games\Rayman 3';
  Candidates[8] := 'D:\SteamLibrary\steamapps\common\Rayman 3';
  Candidates[9] := 'C:\Games\Rayman 3';

  for I := 0 to GetArrayLength(Candidates) - 1 do
  begin
    if IsValidRayman3Root(Candidates[I]) then
    begin
      Result := Candidates[I];
      Exit;
    end;
  end;

  Result := 'C:\GOG Games\Rayman 3';
end;

function NextButtonClick(CurPageID: Integer): Boolean;
var
  Selected: string;
  ParentDir: string;
begin
  Result := True;
  if CurPageID = wpSelectDir then
  begin
    Selected := RemoveBackslashUnlessRoot(Trim(WizardDirValue));

    // If the user selected the Gamedatabin subfolder directly, resolve its parent folder automatically.
    if HasValidGameData(Selected) then
    begin
      ParentDir := ExtractFileDir(Selected);
      if (ParentDir <> '') and IsValidRayman3Root(ParentDir) then
      begin
        WizardForm.DirEdit.Text := ParentDir;
        Result := True;
        Exit;
      end;
    end;

    if not IsValidRayman3Root(Selected) then
    begin
      MsgBox(
        'A pre-installed copy of Rayman 3: Hoodlum Havoc is required.' + #13#10 + #13#10 +
        'Could not find a complete Gamedatabin folder (fix.lvl, tex32_1.cnt, tex32_2.cnt, vignette.cnt) inside:' + #13#10 +
        Selected + #13#10 + #13#10 +
        'Please install Rayman 3 first, or browse to your existing Rayman 3 game folder.',
        mbError,
        MB_OK
      );
      Result := False;
    end;
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  AppDir, OrigExe, BackupExe, ModExe: string;
begin
  if (CurStep = ssPostInstall) and WizardIsTaskSelected('replacelauncher') then
  begin
    AppDir := ExpandConstant('{app}');
    OrigExe := AddBackslash(AppDir) + 'Rayman3.exe';
    BackupExe := AddBackslash(AppDir) + 'Rayman3_Original.exe';
    ModExe := AddBackslash(AppDir) + '{#MyAppExeName}';

    if FileExists(OrigExe) and (not FileExists(BackupExe)) then
    begin
      RenameFile(OrigExe, BackupExe);
    end;
    if FileExists(ModExe) and (not FileExists(OrigExe)) then
    begin
      FileCopy(ModExe, OrigExe, False);
    end;
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  AppDir, OrigExe, BackupExe: string;
begin
  if CurUninstallStep = usPostUninstall then
  begin
    AppDir := ExpandConstant('{app}');
    OrigExe := AddBackslash(AppDir) + 'Rayman3.exe';
    BackupExe := AddBackslash(AppDir) + 'Rayman3_Original.exe';

    if FileExists(BackupExe) then
    begin
      if FileExists(OrigExe) then
        DeleteFile(OrigExe);
      RenameFile(BackupExe, OrigExe);
    end;
  end;
end;
