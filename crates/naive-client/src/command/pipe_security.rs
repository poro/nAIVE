//! Current-user security descriptor for the Windows command named pipe.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr;

use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, HANDLE};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, TokenUser, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

/// Owns a security descriptor that named-pipe creation can borrow.
pub struct PipeSecurity {
    descriptor: *mut core::ffi::c_void,
    attributes: SECURITY_ATTRIBUTES,
}

impl PipeSecurity {
    pub fn current_user() -> Result<Self, String> {
        let sid = current_user_sid_string()?;
        // Protected DACL: only this user and SYSTEM can open the pipe.
        let sddl = format!("D:P(A;;GA;;;{sid})(A;;GA;;;SY)");
        let wide: Vec<u16> = OsStr::new(&sddl).encode_wide().chain(Some(0)).collect();
        let mut descriptor = ptr::null_mut();
        let converted = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                wide.as_ptr(),
                SDDL_REVISION_1,
                &mut descriptor,
                ptr::null_mut(),
            )
        };
        if converted == 0 || descriptor.is_null() {
            return Err(format!(
                "Cannot build command pipe security descriptor: {}",
                std::io::Error::last_os_error()
            ));
        }
        let attributes = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        Ok(Self {
            descriptor,
            attributes,
        })
    }

    pub fn attributes_ptr(&mut self) -> *mut core::ffi::c_void {
        (&mut self.attributes as *mut SECURITY_ATTRIBUTES).cast()
    }
}

impl Drop for PipeSecurity {
    fn drop(&mut self) {
        if !self.descriptor.is_null() {
            unsafe {
                LocalFree(self.descriptor);
            }
            self.descriptor = ptr::null_mut();
        }
    }
}

// The descriptor is only used from the command-pipe thread after creation.
unsafe impl Send for PipeSecurity {}

fn current_user_sid_string() -> Result<String, String> {
    let mut token: HANDLE = ptr::null_mut();
    let opened = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) };
    if opened == 0 {
        return Err(format!(
            "Cannot open process token: {}",
            std::io::Error::last_os_error()
        ));
    }
    let result = token_user_sid_string(token);
    unsafe {
        CloseHandle(token);
    }
    result
}

fn token_user_sid_string(token: HANDLE) -> Result<String, String> {
    let mut needed = 0u32;
    unsafe {
        GetTokenInformation(token, TokenUser, ptr::null_mut(), 0, &mut needed);
    }
    if needed == 0 {
        return Err(format!(
            "Cannot size process token user: {}",
            std::io::Error::last_os_error()
        ));
    }
    let mut buffer = vec![0u8; needed as usize];
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenUser,
            buffer.as_mut_ptr().cast(),
            needed,
            &mut needed,
        )
    };
    if ok == 0 {
        return Err(format!(
            "Cannot read process token user: {}",
            std::io::Error::last_os_error()
        ));
    }
    let user = unsafe { &*(buffer.as_ptr() as *const TOKEN_USER) };
    let mut sid_ptr = ptr::null_mut();
    let converted = unsafe { ConvertSidToStringSidW(user.User.Sid, &mut sid_ptr) };
    if converted == 0 || sid_ptr.is_null() {
        return Err(format!(
            "Cannot stringify process user SID: {}",
            std::io::Error::last_os_error()
        ));
    }
    let sid = unsafe {
        let mut len = 0;
        while *sid_ptr.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(sid_ptr, len))
    };
    unsafe {
        LocalFree(sid_ptr.cast());
    }
    Ok(sid)
}
