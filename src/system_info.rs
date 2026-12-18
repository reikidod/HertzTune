use thiserror::Error;

#[derive(Debug, Error)]
pub enum SystemInfoError {
    #[error("Не удалось проверить токен доступа Windows: {0}")]
    Token(String),
    #[error("Не удалось запустить повышенный экземпляр HertzTune: {0}")]
    Elevation(String),
    #[cfg(not(windows))]
    #[error("Операция доступна только в Windows")]
    Unsupported,
}

#[cfg(windows)]
pub fn is_elevated() -> Result<bool, SystemInfoError> {
    use std::{mem::size_of, ptr::null_mut};
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY},
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };

    let mut token = null_mut();
    // SAFETY: GetCurrentProcess returns a pseudo-handle; token is a valid output pointer.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(SystemInfoError::Token(std::io::Error::last_os_error().to_string()));
    }

    let mut elevation: TOKEN_ELEVATION = unsafe { std::mem::zeroed() };
    let mut returned = 0_u32;
    // SAFETY: The buffer is large enough for TOKEN_ELEVATION and remains valid for the call.
    let result = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            &mut elevation as *mut _ as *mut _,
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        )
    };
    // SAFETY: token was created by OpenProcessToken and is closed exactly once.
    unsafe { CloseHandle(token) };

    if result == 0 {
        return Err(SystemInfoError::Token(std::io::Error::last_os_error().to_string()));
    }
    Ok(elevation.TokenIsElevated != 0)
}

#[cfg(not(windows))]
pub fn is_elevated() -> Result<bool, SystemInfoError> {
    Ok(false)
}

/// Launches a second instance through the Windows UAC consent flow.
/// The current process remains alive; the caller decides when to exit.
#[cfg(windows)]
pub fn restart_as_administrator_with_args(extra_args: &[String]) -> Result<(), SystemInfoError> {
    use std::{ffi::OsStr, os::windows::ffi::OsStrExt};
    use windows_sys::Win32::UI::{
        Shell::ShellExecuteW,
        WindowsAndMessaging::SW_SHOWNORMAL,
    };

    fn wide(value: &OsStr) -> Vec<u16> {
        value.encode_wide().chain(std::iter::once(0)).collect()
    }

    fn quote_argument(argument: &OsStr) -> String {
        quote_windows_argument(&argument.to_string_lossy())
    }

    let executable = std::env::current_exe()
        .map_err(|error| SystemInfoError::Elevation(error.to_string()))?;
    let parameters = std::env::args_os()
        .skip(1)
        .map(|argument| quote_argument(&argument))
        .chain(extra_args.iter().map(|argument| quote_argument(OsStr::new(argument))))
        .collect::<Vec<_>>()
        .join(" ");
    let operation = wide(OsStr::new("runas"));
    let file = wide(executable.as_os_str());
    let parameters = wide(OsStr::new(&parameters));

    // SAFETY: All strings are NUL-terminated UTF-16 buffers valid for the duration of the call.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            file.as_ptr(),
            parameters.as_ptr(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        ) as isize
    };

    if result <= 32 {
        return Err(SystemInfoError::Elevation(format!(
            "ShellExecuteW вернул код {result}"
        )));
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn restart_as_administrator_with_args(_: &[String]) -> Result<(), SystemInfoError> {
    Err(SystemInfoError::Unsupported)
}

#[cfg(windows)]
fn quote_windows_argument(value: &str) -> String {
    use std::ffi::OsStr;
    // Keep quoting in one implementation so it can be tested independently.
    fn quote(argument: &OsStr) -> String {
        let value = argument.to_string_lossy();
        let mut quoted = String::from("\"");
        let mut backslashes = 0usize;
        for character in value.chars() {
            match character {
                '\\' => backslashes += 1,
                '"' => {
                    for _ in 0..(backslashes * 2 + 1) {
                        quoted.push('\\');
                    }
                    quoted.push('"');
                    backslashes = 0;
                }
                _ => {
                    for _ in 0..backslashes {
                        quoted.push('\\');
                    }
                    quoted.push(character);
                    backslashes = 0;
                }
            }
        }
        for _ in 0..(backslashes * 2) {
            quoted.push('\\');
        }
        quoted.push('"');
        quoted
    }
    quote(OsStr::new(value))
}

#[cfg(not(windows))]
fn quote_windows_argument(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

#[cfg(test)]
mod tests {
    use super::quote_windows_argument;

    #[test]
    fn windows_argument_quoting_preserves_spaces_quotes_and_trailing_slashes() {
        assert_eq!(quote_windows_argument("plain"), "\"plain\"");
        assert_eq!(quote_windows_argument("path with spaces"), "\"path with spaces\"");
        assert_eq!(quote_windows_argument("contains\"quote"), "\"contains\\\"quote\"");
        assert_eq!(quote_windows_argument("trailing\\\\"), "\"trailing\\\\\\\\\"");
    }
}
