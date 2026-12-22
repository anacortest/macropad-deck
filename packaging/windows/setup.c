#define COBJMACROS
#define _UNICODE
#include <windows.h>
#include <shlobj.h>
#include <strsafe.h>

#define TITLE L"Macro Deck Setup"
#define KEY L"Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\MacroDeck-30C063EE"
#define APP_NAME L"Macro Deck"
static WCHAR folder[MAX_PATH], app[MAX_PATH], remover[MAX_PATH], license_path[MAX_PATH], link[MAX_PATH];
static int error(LPCWSTR message) {
    MessageBoxW(NULL, message, TITLE, MB_ICONERROR);
    return 1;
}
static BOOL paths(void) {
    WCHAR local[MAX_PATH], programs[MAX_PATH];
    return SUCCEEDED(SHGetFolderPathW(NULL, CSIDL_LOCAL_APPDATA, NULL, 0, local)) &&
        SUCCEEDED(SHGetFolderPathW(NULL, CSIDL_PROGRAMS, NULL, 0, programs)) &&
        SUCCEEDED(StringCchPrintfW(folder,MAX_PATH,L"%s\\Programs\\Macro Deck",local)) &&
        SUCCEEDED(StringCchPrintfW(app,MAX_PATH,L"%s\\MacroDeck.exe",folder)) &&
        SUCCEEDED(StringCchPrintfW(remover,MAX_PATH,L"%s\\Uninstall.exe",folder)) &&
        SUCCEEDED(StringCchPrintfW(license_path,MAX_PATH,L"%s\\LICENSE.txt",folder)) &&
        SUCCEEDED(StringCchPrintfW(link,MAX_PATH,L"%s\\Macro Deck.lnk",programs));
}
#ifdef REMOVE_APP
static BOOL remove_file(LPCWSTR name) {
    return DeleteFileW(name) || GetLastError()==ERROR_FILE_NOT_FOUND;
}
static int setup(void) {
    if (MessageBoxW(NULL,L"Remove Macro Deck for this user?\n\nYour profiles and settings will be kept.",
                    TITLE,MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2)!=IDYES) return 0;
    if (!remove_file(app) || !remove_file(license_path) || !remove_file(link))
        return error(L"Could not remove Macro Deck. Close the dock and try again.");
    // Running images cannot be deleted in place. Move the small helper to
    // the user's temporary workspace, where normal temp cleanup can remove it.
    WCHAR temp[MAX_PATH], pending[MAX_PATH];
    DWORD length=GetTempPathW(MAX_PATH,temp);
    if (!length || length>=MAX_PATH || !GetTempFileNameW(temp,L"MDU",0,pending))
        return error(L"Could not create the temporary uninstall path.");
    if (!MoveFileExW(remover,pending,MOVEFILE_REPLACE_EXISTING)) {
        DeleteFileW(pending);
        return error(L"Could not move the uninstaller to the temporary folder.");
    }
    RemoveDirectoryW(folder); // Never remove unrelated files.
    LONG result=RegDeleteKeyW(HKEY_CURRENT_USER, KEY);
    if (result!=ERROR_SUCCESS && result!=ERROR_FILE_NOT_FOUND)
        return error(L"Could not remove the Installed apps entry.");
    MessageBoxW(NULL,L"Macro Deck has been removed. Your settings were kept.",TITLE,MB_OK);
    return 0;
}
#else
static BOOL extract(WORD id,LPCWSTR dest) {
    HRSRC res=FindResourceW(NULL,MAKEINTRESOURCEW(id),RT_RCDATA);
    if (!res) return FALSE;
    DWORD size=SizeofResource(NULL,res), written=0;
    const void *bytes=LockResource(LoadResource(NULL,res));
    WCHAR tmp[MAX_PATH];
    if (!bytes || !size || !GetTempFileNameW(folder,L"MD",0,tmp)) return FALSE;
    HANDLE h=CreateFileW(tmp,GENERIC_WRITE,0,NULL,TRUNCATE_EXISTING,FILE_ATTRIBUTE_NORMAL,NULL);
    BOOL ok=h!=INVALID_HANDLE_VALUE && WriteFile(h,bytes,size,&written,NULL) && written==size;
    if (h!=INVALID_HANDLE_VALUE) CloseHandle(h);
    if (ok && MoveFileExW(tmp,dest,MOVEFILE_REPLACE_EXISTING|MOVEFILE_WRITE_THROUGH)) return TRUE;
    DeleteFileW(tmp);
    return FALSE;
}
static BOOL shortcut(void) {
    IShellLinkW *s=NULL;
    IPersistFile *file=NULL;
    HRESULT hr=CoCreateInstance(&CLSID_ShellLink,NULL,CLSCTX_INPROC_SERVER,&IID_IShellLinkW,(void**)&s);
    if (SUCCEEDED(hr)) hr=IShellLinkW_SetPath(s,app);
    if (SUCCEEDED(hr)) hr=IShellLinkW_SetWorkingDirectory(s,folder);
    if (SUCCEEDED(hr)) hr=IShellLinkW_QueryInterface(s,&IID_IPersistFile,(void**)&file);
    if (SUCCEEDED(hr)) hr=IPersistFile_Save(file,link,TRUE);
    if (file) IPersistFile_Release(file);
    if (s) IShellLinkW_Release(s);
    return SUCCEEDED(hr);
}
static BOOL property(HKEY key,LPCWSTR name,LPCWSTR value) {
    return RegSetValueExW(key,name,0,REG_SZ,(const BYTE*)value,
                           (lstrlenW(value)+1)*sizeof(WCHAR))==ERROR_SUCCESS;
}
static BOOL register_app(void) {
    HKEY key;
    WCHAR command[MAX_PATH+3];
    StringCchPrintfW(command,ARRAYSIZE(command),L"\"%s\"",remover);
    if (RegCreateKeyExW(HKEY_CURRENT_USER,KEY,0,NULL,0,KEY_SET_VALUE,NULL,&key,NULL)!=ERROR_SUCCESS)
        return FALSE;
    DWORD yes=1;
    BOOL ok=property(key,L"UninstallString",command) &&
        property(key,L"DisplayName",APP_NAME) && property(key,L"DisplayVersion",L"" APP_VERSION) &&
        property(key,L"InstallLocation",folder) && property(key,L"DisplayIcon",app) &&
        RegSetValueExW(key,L"NoModify",0,REG_DWORD,(BYTE*)&yes,sizeof yes)==ERROR_SUCCESS &&
        RegSetValueExW(key,L"NoRepair",0,REG_DWORD,(BYTE*)&yes,sizeof yes)==ERROR_SUCCESS;
    RegCloseKey(key);
    return ok;
}
static int setup(void) {
    WCHAR prompt[768];
    StringCchPrintfW(prompt,ARRAYSIZE(prompt),
        L"Install Macro Deck " APP_VERSION L" for this user?\n\n%s\n\n"
        L"Licensed under GPL-3.0-or-later. See LICENSE.txt in the installation folder.\n\n"
        L"Setup will add a Start menu shortcut and keep your profiles and settings.",folder);
    if (MessageBoxW(NULL,prompt,TITLE,MB_OKCANCEL|MB_ICONINFORMATION)!=IDOK) return 0;
    if (FindWindowW(L"MacroDeckDock",NULL))
        return error(L"Close the running Macro Deck with its X button, then run Setup again.");
    WCHAR existing[MAX_PATH];
    DWORD size=sizeof(existing);
    LONG status=RegGetValueW(HKEY_CURRENT_USER,KEY,L"InstallLocation",RRF_RT_REG_SZ,NULL,existing,&size);
    if (status!=ERROR_SUCCESS || lstrcmpiW(existing,folder)) {
        if (GetFileAttributesW(app)!=INVALID_FILE_ATTRIBUTES ||
            GetFileAttributesW(remover)!=INVALID_FILE_ATTRIBUTES ||
            GetFileAttributesW(license_path)!=INVALID_FILE_ATTRIBUTES ||
            GetFileAttributesW(link)!=INVALID_FILE_ATTRIBUTES)
            return error(L"Another application already uses the Macro Deck program or shortcut path. No files were replaced.");
    }
    int result=SHCreateDirectoryExW(NULL,folder,NULL);
    if (result!=ERROR_SUCCESS && result!=ERROR_ALREADY_EXISTS)
        return error(L"Cannot create the installation folder.");
    if (!extract(101,app) || !extract(102,remover) || !extract(103,license_path) ||
        !register_app() || !shortcut())
        return error(L"Installation incomplete. Check free space and folder permissions, then run Setup again.");
    if (MessageBoxW(NULL,L"Macro Deck is installed. Launch it now?",TITLE,MB_YESNO|MB_ICONQUESTION)==IDYES &&
        (INT_PTR)ShellExecuteW(NULL,L"open",app,NULL,folder,SW_SHOWNORMAL)<=32)
        return error(L"Macro Deck could not start. Try the Start menu shortcut.");
    return 0;
}
#endif
int WINAPI wWinMain(HINSTANCE instance,HINSTANCE previous,PWSTR args,int show) {
    (void)instance; (void)previous; (void)args; (void)show;
    if (FAILED(CoInitializeEx(NULL,COINIT_APARTMENTTHREADED)))
        return error(L"Windows shell initialization failed.");
    int result=paths()?setup():error(L"Could not locate the user installation folders.");
    CoUninitialize();
    return result;
}
