use std::path::Path;

#[test]
fn generate_bindings() {
    let out_path = Path::new("src/bindings.rs");
    let existing = std::fs::read_to_string(out_path).unwrap();

    windows_bindgen::builder()
        .sys()
        .filters([
            "AssignProcessToJobObject",
            "CloseHandle",
            "CoTaskMemFree",
            "CreateFileW",
            "CreateJobObjectW",
            "CreateToolhelp32Snapshot",
            "DeviceIoControl",
            "DuplicateHandle",
            "ERROR_FILE_NOT_FOUND",
            "ERROR_INVALID_DATA",
            "FALSE",
            "FILE_FLAG_BACKUP_SEMANTICS",
            "FILE_FLAG_DELETE_ON_CLOSE",
            "FILE_FLAG_OPEN_REPARSE_POINT",
            "FILE_SHARE_DELETE",
            "FILE_SHARE_READ",
            "FILE_SHARE_WRITE",
            "FOLDERID_LocalAppData",
            "FOLDERID_RoamingAppData",
            "FSCTL_SET_REPARSE_POINT",
            "GENERIC_WRITE",
            "GetCurrentProcess",
            "GetCurrentProcessId",
            "GetModuleHandleA",
            "GetNativeSystemInfo",
            "GetProcAddress",
            "HWND_BROADCAST",
            "INFINITE",
            "INVALID_HANDLE_VALUE",
            "IO_REPARSE_TAG_MOUNT_POINT",
            "IsProcessInJob",
            "JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE",
            "JOB_OBJECT_LIMIT_PROCESS_MEMORY",
            "JOBOBJECT_EXTENDED_LIMIT_INFORMATION",
            "JobObjectExtendedLimitInformation",
            "KF_FLAG_DONT_VERIFY",
            "LOAD_LIBRARY_SEARCH_SYSTEM32",
            "OPEN_EXISTING",
            "OpenProcess",
            "PROCESSENTRY32",
            "Process32First",
            "Process32Next",
            "QueryInformationJobObject",
            "SendMessageTimeoutA",
            "SetConsoleCtrlHandler",
            "SetDefaultDllDirectories",
            "SetInformationJobObject",
            "SHGetKnownFolderPath",
            "SMTO_ABORTIFHUNG",
            "SYNCHRONIZE",
            "TH32CS_SNAPPROCESS",
            "TRUE",
            "WAIT_OBJECT_0",
            "WaitForSingleObject",
            "WM_SETTINGCHANGE",
        ])
        .output(out_path)
        .write();

    assert_eq!(
        existing,
        std::fs::read_to_string(out_path).unwrap(),
        "outdated generated code detected at `{}`, the file has been updated in place",
        out_path.display(),
    );
}
