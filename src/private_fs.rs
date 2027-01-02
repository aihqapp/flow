//! Windows counterpart of private Unix directories and no-follow file opens.
//! Inspect the opened object so a path replacement cannot change the ACL checked.
use std::{
    fs::{self, File},
    io::{self, Error, ErrorKind},
    os::windows::{
        ffi::OsStrExt,
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle},
    },
    path::Path,
    ptr::{addr_of_mut, null_mut},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE, LocalFree},
    Security::{Authorization::*, *},
    Storage::FileSystem::*,
    System::Threading::{GetCurrentProcess, OpenProcessToken},
};

fn denied() -> Error {
    Error::new(
        ErrorKind::PermissionDenied,
        "Use a private Flow directory owned by the current user",
    )
}

fn success(value: i32) -> io::Result<()> {
    if value == 0 {
        Err(Error::last_os_error())
    } else {
        Ok(())
    }
}

fn status(code: u32) -> io::Result<()> {
    if code == 0 {
        Ok(())
    } else {
        Err(Error::from_raw_os_error(code as i32))
    }
}

struct Descriptor(PSECURITY_DESCRIPTOR);
impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: GetSecurityInfo returns a LocalAlloc buffer.
        unsafe {
            LocalFree(self.0);
        }
    }
}

fn info(file: &File) -> io::Result<BY_HANDLE_FILE_INFORMATION> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: file remains live and the output buffer has the required layout.
    unsafe {
        success(GetFileInformationByHandle(file.as_raw_handle(), &mut info))?;
    }
    if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(denied());
    }
    Ok(info)
}

pub(crate) fn identity(file: &File) -> io::Result<(u64, u64)> {
    let i = info(file)?;
    Ok((
        i.dwVolumeSerialNumber.into(),
        (u64::from(i.nFileIndexHigh) << 32) | u64::from(i.nFileIndexLow),
    ))
}

// TOKEN_USER contains pointers back into the buffer. Keep it aligned and in
// place for the callback. One SID cannot exceed SECURITY_MAX_SID_SIZE bytes.
fn with_user<T>(f: impl FnOnce(PSID) -> io::Result<T>) -> io::Result<T> {
    let mut buffer = [0usize; 64];
    let mut token = null_mut();
    let mut size = 0;
    // SAFETY: live aligned output storage, token closed once, SID borrowed
    // only during the callback, and only on successful GetTokenInformation.
    unsafe {
        success(OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_QUERY,
            &mut token,
        ))?;
        let result = success(GetTokenInformation(
            token,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            std::mem::size_of_val(&buffer) as u32,
            &mut size,
        ));
        CloseHandle(token);
        result?;
        f((*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid)
    }
}

fn verify(file: &File) -> io::Result<()> {
    with_user(|user| {
        let mut owner = null_mut();
        let mut acl = null_mut();
        let mut descriptor = null_mut();
        // SAFETY: owner and ACL point inside the returned descriptor. Inspect
        // ordinary allow ACEs only. Unknown ACE kinds fail closed.
        unsafe {
            status(GetSecurityInfo(
                file.as_raw_handle(),
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
                &mut owner,
                null_mut(),
                &mut acl,
                null_mut(),
                &mut descriptor,
            ))?;
            let _descriptor = Descriptor(descriptor);
            if owner.is_null()
                || EqualSid(owner, user) == 0
                || acl.is_null()
                || IsValidAcl(acl) == 0
            {
                return Err(denied());
            }
            for index in 0..u32::from((*acl).AceCount) {
                let mut ptr = null_mut();
                success(GetAce(acl, index, &mut ptr))?;
                let ace = ptr.cast::<ACCESS_ALLOWED_ACE>();
                if (*ace).Header.AceType != 0 {
                    return Err(denied());
                }
                let sid = addr_of_mut!((*ace).SidStart).cast();
                if EqualSid(user, sid) == 0
                    && IsWellKnownSid(sid, WinLocalSystemSid) == 0
                    && IsWellKnownSid(sid, WinBuiltinAdministratorsSid) == 0
                {
                    return Err(denied());
                }
            }
        }
        Ok(())
    })
}

pub(crate) fn check(file: &File) -> io::Result<()> {
    if !file.metadata()?.is_file() || info(file)?.nNumberOfLinks != 1 {
        return Err(denied());
    }
    verify(file)
}

pub(crate) fn read(path: &Path) -> io::Result<File> {
    let file = File::options()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    check(&file)?;
    Ok(file)
}

pub(crate) fn directory(path: &Path) -> io::Result<File> {
    File::options()
        .read(true)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
}

/// Only for a freshly created, empty directory, never an existing user path.
pub(crate) fn protect(path: &Path) -> io::Result<()> {
    let file = File::options()
        .access_mode(READ_CONTROL | WRITE_OWNER | WRITE_DAC | FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    if info(&file)?.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
        return Err(denied());
    }
    with_acl(|user, acl| {
        // SAFETY: checked directory handle and ACL borrowed through this call.
        unsafe {
            status(SetSecurityInfo(
                file.as_raw_handle(),
                SE_FILE_OBJECT,
                OWNER_SECURITY_INFORMATION
                    | DACL_SECURITY_INFORMATION
                    | PROTECTED_DACL_SECURITY_INFORMATION,
                user,
                null_mut(),
                acl,
                null_mut(),
            ))
        }
    })?;
    verify(&file)
}

fn with_acl<T>(f: impl FnOnce(PSID, *mut ACL) -> io::Result<T>) -> io::Result<T> {
    with_user(|user| {
        let mut buffer = [0u32; 64];
        let acl = buffer.as_mut_ptr().cast();
        // SAFETY: aligned buffer larger than ACL header + one maximum-size
        // allow ACE. The SID and file handle remain live throughout.
        unsafe {
            success(InitializeAcl(
                acl,
                std::mem::size_of_val(&buffer) as u32,
                ACL_REVISION,
            ))?;
            success(AddAccessAllowedAceEx(
                acl,
                ACL_REVISION,
                SUB_CONTAINERS_AND_OBJECTS_INHERIT,
                FILE_ALL_ACCESS,
                user,
            ))?;
        }
        f(user, acl)
    })
}

// An elevated token can default to Administrators as owner. Inheritance
// propagates access rules but not the user SID, so set both at creation.
fn with_attributes<T>(
    path: &Path,
    f: impl FnOnce(*const u16, &SECURITY_ATTRIBUTES) -> io::Result<T>,
) -> io::Result<T> {
    // Protect at creation so another first-launch process cannot open an
    // inherited, permissive directory before we have finished setting up.
    let mut name: Vec<_> = path.as_os_str().encode_wide().collect();
    if name.contains(&0) {
        return Err(denied());
    }
    name.push(0);
    with_acl(|user, acl| {
        let mut descriptor = SECURITY_DESCRIPTOR::default();
        let ptr = (&mut descriptor as *mut SECURITY_DESCRIPTOR).cast();
        // SAFETY: the descriptor, ACL and NUL-terminated path all live until
        // CreateDirectoryW returns. SECURITY_DESCRIPTOR_REVISION is 1.
        unsafe {
            success(InitializeSecurityDescriptor(ptr, 1))?;
            success(SetSecurityDescriptorOwner(ptr, user, 0))?;
            success(SetSecurityDescriptorDacl(ptr, 1, acl, 0))?;
            success(SetSecurityDescriptorControl(
                ptr,
                SE_DACL_PROTECTED,
                SE_DACL_PROTECTED,
            ))?;
            let attrs = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: ptr,
                bInheritHandle: 0,
            };
            f(name.as_ptr(), &attrs)
        }
    })
}

fn writable(path: &Path, disposition: FILE_CREATION_DISPOSITION) -> io::Result<File> {
    let file = with_attributes(path, |name, attrs| {
        // SAFETY: NUL-terminated path and descriptor remain valid through
        // CreateFileW. Transfer the returned handle to File exactly once.
        unsafe {
            let handle = CreateFileW(
                name,
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                attrs,
                disposition,
                FILE_FLAG_OPEN_REPARSE_POINT,
                null_mut(),
            );
            if handle == INVALID_HANDLE_VALUE {
                return Err(Error::last_os_error());
            }
            Ok(File::from_raw_handle(handle))
        }
    })?;
    // OPEN_ALWAYS does not change an existing object's security descriptor.
    check(&file)?;
    Ok(file)
}

pub(crate) fn create_new(path: &Path) -> io::Result<File> {
    writable(path, CREATE_NEW)
}
pub(crate) fn open_or_create(path: &Path) -> io::Result<File> {
    writable(path, OPEN_ALWAYS)
}

pub(crate) fn create_dir_all(path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    // SAFETY: the path and descriptor are borrowed for the synchronous call.
    let created = with_attributes(path, |name, attrs| unsafe {
        success(CreateDirectoryW(name, attrs))
    });
    if let Err(error) = created
        && error.kind() != ErrorKind::AlreadyExists
    {
        return Err(error);
    }
    let file = directory(path)?;
    if info(&file)?.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
        return Err(denied());
    }
    verify(&file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn existing_directory_with_foreign_access_is_rejected() -> io::Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("data");
        create_dir_all(&path)?;
        assert!(
            std::process::Command::new("icacls.exe")
                .arg(&path)
                .args(["/grant", "*S-1-1-0:(R)"])
                .output()?
                .status
                .success()
        );
        assert_eq!(
            create_dir_all(&path).unwrap_err().kind(),
            ErrorKind::PermissionDenied
        );
        Ok(())
    }

    #[test]
    fn inherited_acl_and_hard_link_rejection() -> io::Result<()> {
        let tmp = tempfile::tempdir()?;
        protect(tmp.path())?;
        let dir = tmp.path().join("private 🏠");
        create_dir_all(&dir)?;
        create_dir_all(&dir)?;
        let path = dir.join("history");
        create_new(&path)?;
        assert_eq!(
            create_new(&path).unwrap_err().kind(),
            ErrorKind::AlreadyExists
        );
        open_or_create(&path)?;
        fs::write(&path, "test")?;
        let before = identity(&read(&path)?)?;
        assert_eq!(before, identity(&read(&path)?)?);
        fs::hard_link(&path, dir.join("other"))?;
        assert_eq!(read(&path).unwrap_err().kind(), ErrorKind::PermissionDenied);
        Ok(())
    }
}
