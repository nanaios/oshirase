//! `HKEY_CURRENT_USER` の読み書き。管理者の権限は要らない。

use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, WIN32_ERROR},
        System::Registry::{
            HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegDeleteTreeW, RegSetKeyValueW,
        },
    },
    core::{HSTRING, Result},
};

/// 文字列の値を書く。`None` なら値を消す（前の版が書いた値を残さないため）。キーがなければ作る。
pub(crate) fn set(key: &str, name: &str, value: Option<&str>) -> Result<()> {
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    let Some(value) = value else {
        return ignore_missing(unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &key, &name) });
    };
    let data: Vec<u16> = value.encode_utf16().chain([0]).collect();
    let size = size_of_val(data.as_slice()) as u32;
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &key,
            &name,
            REG_SZ.0,
            Some(data.as_ptr().cast()),
            size,
        )
    }
    .ok()
}

/// キーを中身ごと消す。なければ何もしない。
pub(crate) fn delete(key: &str) -> Result<()> {
    ignore_missing(unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key)) })
}

fn ignore_missing(result: WIN32_ERROR) -> Result<()> {
    if result == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        result.ok()
    }
}

#[cfg(test)]
pub(crate) fn get(key: &str, name: &str) -> Option<String> {
    use windows::Win32::System::Registry::{RRF_RT_REG_SZ, RegGetValueW};
    let mut buffer = [0u16; 1024];
    let mut size = size_of_val(&buffer) as u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            &HSTRING::from(name),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    }
    .ok()
    .ok()?;
    Some(String::from_utf16_lossy(&buffer[..size as usize / 2 - 1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_replaces_and_deletes() {
        let key = format!(r"Software\oshirase-test-{}", std::process::id());
        set(&key, "Name", Some("値 1")).unwrap();
        set(&key, "Name", Some("値 2")).unwrap();
        set(&format!(r"{key}\Sub"), "", Some("既定の値")).unwrap();
        assert_eq!(get(&key, "Name").as_deref(), Some("値 2"));
        assert_eq!(get(&format!(r"{key}\Sub"), "").as_deref(), Some("既定の値"));

        set(&key, "Name", None).unwrap();
        set(&key, "Name", None).unwrap();
        assert_eq!(get(&key, "Name"), None);

        delete(&key).unwrap();
        delete(&key).unwrap();
        assert_eq!(get(&format!(r"{key}\Sub"), ""), None);
    }
}
