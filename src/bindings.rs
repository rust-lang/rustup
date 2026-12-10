windows_link::link!("kernel32.dll" "system" fn AssignProcessToJobObject(hjob : HANDLE, hprocess : HANDLE) -> BOOL);
windows_link::link!("kernel32.dll" "system" fn CloseHandle(hobject : HANDLE) -> BOOL);
windows_link::link!("ole32.dll" "system" fn CoTaskMemFree(pv : LPVOID));
windows_link::link!("kernel32.dll" "system" fn CreateFileW(lpfilename : PCWSTR, dwdesiredaccess : DWORD, dwsharemode : DWORD, lpsecurityattributes : LPSECURITY_ATTRIBUTES, dwcreationdisposition : DWORD, dwflagsandattributes : DWORD, htemplatefile : HANDLE) -> HANDLE);
windows_link::link!("kernel32.dll" "system" fn CreateJobObjectW(lpjobattributes : LPSECURITY_ATTRIBUTES, lpname : PCWSTR) -> HANDLE);
windows_link::link!("kernel32.dll" "system" fn CreateToolhelp32Snapshot(dwflags : DWORD, th32processid : DWORD) -> HANDLE);
windows_link::link!("kernel32.dll" "system" fn DeviceIoControl(hdevice : HANDLE, dwiocontrolcode : DWORD, lpinbuffer : LPVOID, ninbuffersize : DWORD, lpoutbuffer : LPVOID, noutbuffersize : DWORD, lpbytesreturned : LPDWORD, lpoverlapped : LPOVERLAPPED) -> BOOL);
windows_link::link!("kernel32.dll" "system" fn DuplicateHandle(hsourceprocesshandle : HANDLE, hsourcehandle : HANDLE, htargetprocesshandle : HANDLE, lptargethandle : LPHANDLE, dwdesiredaccess : DWORD, binherithandle : BOOL, dwoptions : DWORD) -> BOOL);
windows_link::link!("kernel32.dll" "system" fn GetCurrentProcess() -> HANDLE);
windows_link::link!("kernel32.dll" "system" fn GetCurrentProcessId() -> DWORD);
windows_link::link!("kernel32.dll" "system" fn GetModuleHandleA(lpmodulename : PCSTR) -> HMODULE);
windows_link::link!("kernel32.dll" "system" fn GetNativeSystemInfo(lpsysteminfo : LPSYSTEM_INFO));
windows_link::link!("kernel32.dll" "system" fn GetProcAddress(hmodule : HMODULE, lpprocname : PCSTR) -> FARPROC);
windows_link::link!("kernel32.dll" "system" fn IsProcessInJob(processhandle : HANDLE, jobhandle : HANDLE, result : PBOOL) -> BOOL);
windows_link::link!("kernel32.dll" "system" fn OpenProcess(dwdesiredaccess : DWORD, binherithandle : BOOL, dwprocessid : DWORD) -> HANDLE);
windows_link::link!("kernel32.dll" "system" fn Process32First(hsnapshot : HANDLE, lppe : LPPROCESSENTRY32) -> BOOL);
windows_link::link!("kernel32.dll" "system" fn Process32Next(hsnapshot : HANDLE, lppe : LPPROCESSENTRY32) -> BOOL);
windows_link::link!("kernel32.dll" "system" fn QueryInformationJobObject(hjob : HANDLE, jobobjectinformationclass : JOBOBJECTINFOCLASS, lpjobobjectinformation : LPVOID, cbjobobjectinformationlength : DWORD, lpreturnlength : LPDWORD) -> BOOL);
windows_link::link!("shell32.dll" "system" fn SHGetKnownFolderPath(rfid : *const KNOWNFOLDERID, dwflags : DWORD, htoken : HANDLE, ppszpath : *mut PWSTR) -> HRESULT);
windows_link::link!("user32.dll" "system" fn SendMessageTimeoutA(hwnd : HWND, msg : UINT, wparam : WPARAM, lparam : LPARAM, fuflags : UINT, utimeout : UINT, lpdwresult : PDWORD_PTR) -> LRESULT);
windows_link::link!("kernel32.dll" "system" fn SetConsoleCtrlHandler(handlerroutine : PHANDLER_ROUTINE, add : BOOL) -> BOOL);
windows_link::link!("kernel32.dll" "system" fn SetDefaultDllDirectories(directoryflags : DWORD) -> BOOL);
windows_link::link!("kernel32.dll" "system" fn SetInformationJobObject(hjob : HANDLE, jobobjectinformationclass : JOBOBJECTINFOCLASS, lpjobobjectinformation : LPVOID, cbjobobjectinformationlength : DWORD) -> BOOL);
windows_link::link!("kernel32.dll" "system" fn WaitForSingleObject(hhandle : HANDLE, dwmilliseconds : DWORD) -> DWORD);
pub type BOOL = i32;
pub type CHAR = i8;
pub type DWORD = u32;
pub type DWORD_PTR = usize;
pub const ERROR_FILE_NOT_FOUND: i32 = 2;
pub const ERROR_INVALID_DATA: i32 = 13;
pub const FALSE: i32 = 0;
#[cfg(target_arch = "x86")]
pub type FARPROC = Option<unsafe extern "system" fn() -> i32>;
#[cfg(any(
    target_arch = "aarch64",
    target_arch = "arm64ec",
    target_arch = "x86_64"
))]
pub type FARPROC = Option<unsafe extern "system" fn() -> INT_PTR>;
pub const FILE_FLAG_BACKUP_SEMANTICS: i32 = 33554432;
pub const FILE_FLAG_DELETE_ON_CLOSE: i32 = 67108864;
pub const FILE_FLAG_OPEN_REPARSE_POINT: i32 = 2097152;
pub const FILE_SHARE_DELETE: i32 = 4;
pub const FILE_SHARE_READ: i32 = 1;
pub const FILE_SHARE_WRITE: i32 = 2;
pub const FOLDERID_LocalAppData: GUID = GUID {
    data1: 0xf1b32785,
    data2: 0x6fba,
    data3: 0x4fcf,
    data4: [157, 85, 123, 142, 127, 21, 112, 145],
};
pub const FOLDERID_RoamingAppData: GUID = GUID {
    data1: 0x3eb685db,
    data2: 0x65f9,
    data3: 0x4cf6,
    data4: [160, 58, 227, 239, 101, 114, 159, 61],
};
pub const FSCTL_SET_REPARSE_POINT: i32 = 589988;
pub const GENERIC_WRITE: i32 = 1073741824;
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct GUID {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}
pub type HANDLE = *mut core::ffi::c_void;
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct HINSTANCE__ {
    pub unused: i32,
}
pub type HMODULE = *mut HINSTANCE__;
pub type HRESULT = i32;
pub type HWND = *mut HWND__;
pub const HWND_BROADCAST: HWND = 65535 as _;
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct HWND__ {
    pub unused: i32,
}
pub const INFINITE: u32 = 4294967295;
pub type INT_PTR = isize;
pub const INVALID_HANDLE_VALUE: HANDLE = -1 as _;
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct IO_COUNTERS {
    pub ReadOperationCount: ULONGLONG,
    pub WriteOperationCount: ULONGLONG,
    pub OtherOperationCount: ULONGLONG,
    pub ReadTransferCount: ULONGLONG,
    pub WriteTransferCount: ULONGLONG,
    pub OtherTransferCount: ULONGLONG,
}
pub const IO_REPARSE_TAG_MOUNT_POINT: u32 = 2684354563;
pub type JOBOBJECTINFOCLASS = i32;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct JOBOBJECT_BASIC_LIMIT_INFORMATION {
    pub PerProcessUserTimeLimit: LARGE_INTEGER,
    pub PerJobUserTimeLimit: LARGE_INTEGER,
    pub LimitFlags: DWORD,
    pub MinimumWorkingSetSize: SIZE_T,
    pub MaximumWorkingSetSize: SIZE_T,
    pub ActiveProcessLimit: DWORD,
    pub Affinity: ULONG_PTR,
    pub PriorityClass: DWORD,
    pub SchedulingClass: DWORD,
}
impl Default for JOBOBJECT_BASIC_LIMIT_INFORMATION {
    fn default() -> Self {
        unsafe { core::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
    pub BasicLimitInformation: JOBOBJECT_BASIC_LIMIT_INFORMATION,
    pub IoInfo: IO_COUNTERS,
    pub ProcessMemoryLimit: SIZE_T,
    pub JobMemoryLimit: SIZE_T,
    pub PeakProcessMemoryUsed: SIZE_T,
    pub PeakJobMemoryUsed: SIZE_T,
}
impl Default for JOBOBJECT_EXTENDED_LIMIT_INFORMATION {
    fn default() -> Self {
        unsafe { core::mem::zeroed() }
    }
}
pub const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: i32 = 8192;
pub const JOB_OBJECT_LIMIT_PROCESS_MEMORY: i32 = 256;
pub const JobObjectExtendedLimitInformation: JOBOBJECTINFOCLASS = 9;
pub const KF_FLAG_DONT_VERIFY: KNOWN_FOLDER_FLAG = 16384;
pub type KNOWNFOLDERID = GUID;
pub type KNOWN_FOLDER_FLAG = i32;
#[repr(C)]
#[derive(Clone, Copy)]
pub union LARGE_INTEGER {
    pub Anonymous: LARGE_INTEGER_0,
    pub u: LARGE_INTEGER_1,
    pub QuadPart: LONGLONG,
}
impl Default for LARGE_INTEGER {
    fn default() -> Self {
        unsafe { core::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LARGE_INTEGER_0 {
    pub LowPart: DWORD,
    pub HighPart: LONG,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct LARGE_INTEGER_1 {
    pub LowPart: DWORD,
    pub HighPart: LONG,
}
pub const LOAD_LIBRARY_SEARCH_SYSTEM32: i32 = 2048;
pub type LONG = i32;
pub type LONGLONG = i64;
pub type LPARAM = isize;
pub type LPDWORD = *mut u32;
pub type LPHANDLE = *mut *mut core::ffi::c_void;
pub type LPOVERLAPPED = *mut OVERLAPPED;
pub type LPPROCESSENTRY32 = *mut PROCESSENTRY32;
pub type LPSECURITY_ATTRIBUTES = *mut SECURITY_ATTRIBUTES;
pub type LPSYSTEM_INFO = *mut SYSTEM_INFO;
pub type LPVOID = *mut core::ffi::c_void;
pub type LRESULT = isize;
pub type NTSTATUS = i32;
pub const OPEN_EXISTING: i32 = 3;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct OVERLAPPED {
    pub Internal: ULONG_PTR,
    pub InternalHigh: ULONG_PTR,
    pub Anonymous: OVERLAPPED_0,
    pub hEvent: HANDLE,
}
impl Default for OVERLAPPED {
    fn default() -> Self {
        unsafe { core::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union OVERLAPPED_0 {
    pub Anonymous: OVERLAPPED_0_0,
    pub Pointer: PVOID,
}
impl Default for OVERLAPPED_0 {
    fn default() -> Self {
        unsafe { core::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct OVERLAPPED_0_0 {
    pub Offset: DWORD,
    pub OffsetHigh: DWORD,
}
pub type PBOOL = *mut i32;
pub type PCSTR = *const u8;
pub type PCWSTR = *const u16;
pub type PDWORD_PTR = *mut ULONG_PTR;
pub type PHANDLER_ROUTINE = Option<unsafe extern "system" fn(ctrltype: DWORD) -> BOOL>;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PROCESSENTRY32 {
    pub dwSize: DWORD,
    pub cntUsage: DWORD,
    pub th32ProcessID: DWORD,
    pub th32DefaultHeapID: ULONG_PTR,
    pub th32ModuleID: DWORD,
    pub cntThreads: DWORD,
    pub th32ParentProcessID: DWORD,
    pub pcPriClassBase: LONG,
    pub dwFlags: DWORD,
    pub szExeFile: [CHAR; 260],
}
impl Default for PROCESSENTRY32 {
    fn default() -> Self {
        unsafe { core::mem::zeroed() }
    }
}
pub type PVOID = *mut core::ffi::c_void;
pub type PWSTR = *mut u16;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SECURITY_ATTRIBUTES {
    pub nLength: DWORD,
    pub lpSecurityDescriptor: LPVOID,
    pub bInheritHandle: BOOL,
}
impl Default for SECURITY_ATTRIBUTES {
    fn default() -> Self {
        unsafe { core::mem::zeroed() }
    }
}
pub type SIZE_T = usize;
pub const SMTO_ABORTIFHUNG: i32 = 2;
pub const SYNCHRONIZE: i32 = 1048576;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SYSTEM_INFO {
    pub Anonymous: SYSTEM_INFO_0,
    pub dwPageSize: DWORD,
    pub lpMinimumApplicationAddress: LPVOID,
    pub lpMaximumApplicationAddress: LPVOID,
    pub dwActiveProcessorMask: DWORD_PTR,
    pub dwNumberOfProcessors: DWORD,
    pub dwProcessorType: DWORD,
    pub dwAllocationGranularity: DWORD,
    pub wProcessorLevel: WORD,
    pub wProcessorRevision: WORD,
}
impl Default for SYSTEM_INFO {
    fn default() -> Self {
        unsafe { core::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union SYSTEM_INFO_0 {
    pub dwOemId: DWORD,
    pub Anonymous: SYSTEM_INFO_0_0,
}
impl Default for SYSTEM_INFO_0 {
    fn default() -> Self {
        unsafe { core::mem::zeroed() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SYSTEM_INFO_0_0 {
    pub wProcessorArchitecture: WORD,
    pub wReserved: WORD,
}
pub const TH32CS_SNAPPROCESS: i32 = 2;
pub const TRUE: i32 = 1;
pub type UINT = u32;
pub type ULONGLONG = u64;
pub type ULONG_PTR = usize;
pub const WAIT_OBJECT_0: NTSTATUS = 0x0_u32 as _;
pub const WM_SETTINGCHANGE: i32 = 26;
pub type WORD = u16;
pub type WPARAM = usize;
