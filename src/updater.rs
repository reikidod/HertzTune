use reqwest::blocking::Client;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::Path,
    time::Duration,
};

const RELEASE_API: &str =
    "https://api.github.com/repos/reikidod/HertzTune/releases/latest";
const MAX_UPDATE_BYTES: u64 = 100 * 1024 * 1024;

#[derive(Debug)]
pub enum UpdateResult {
    Status(String),
    Restarting(String),
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    assets: Vec<ReleaseAsset>,
}

#[derive(Debug, Deserialize)]
struct ReleaseAsset {
    name: String,
    browser_download_url: String,
    size: u64,
    digest: Option<String>,
}

pub fn install_latest() -> Result<UpdateResult, String> {
    #[cfg(windows)]
    {
        install_latest_windows()
    }

    #[cfg(not(windows))]
    {
        Err("Тихое обновление поддерживается только в Windows.".into())
    }
}

#[cfg(windows)]
fn install_latest_windows() -> Result<UpdateResult, String> {
    let client = Client::builder()
        .user_agent(concat!("HertzTune-Updater/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(|error| format!("Не удалось подготовить HTTP-клиент: {error}"))?;

    let release_body = client
        .get(RELEASE_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .and_then(reqwest::blocking::Response::error_for_status)
        .map_err(|error| format!("Не удалось получить GitHub Release: {error}"))?
        .text()
        .map_err(|error| format!("Не удалось прочитать список релизов: {error}"))?;

    let release: GitHubRelease = serde_json::from_str(&release_body)
        .map_err(|error| format!("GitHub вернул некорректные данные релиза: {error}"))?;

    if !is_newer_version(env!("CARGO_PKG_VERSION"), &release.tag_name) {
        return Ok(UpdateResult::Status(format!(
            "Установлена последняя версия HertzTune {}.",
            release.tag_name
        )));
    }

    let executable = std::env::current_exe()
        .map_err(|error| format!("Не удалось определить путь HertzTune: {error}"))?;
    let install_dir = executable
        .parent()
        .ok_or_else(|| "Не удалось определить папку приложения.".to_string())?
        .to_path_buf();
    let portable = install_dir.join("portable.mode").is_file();

    let asset_name = if portable {
        "hertztune-x86_64-pc-windows-msvc.exe"
    } else {
        "HertzTune-Setup-x64.exe"
    };

    let asset = release
        .assets
        .iter()
        .find(|asset| asset.name == asset_name)
        .ok_or_else(|| format!("В релизе {} не найден файл {asset_name}.", release.tag_name))?;

    if asset.size == 0 || asset.size > MAX_UPDATE_BYTES {
        return Err(format!(
            "Размер файла обновления выглядит некорректным: {} байт.",
            asset.size
        ));
    }
    validate_release_asset_url(&asset.browser_download_url)?;

    let expected_hash = match asset.digest.as_deref() {
        Some(digest) => parse_sha256_digest(digest)
            .ok_or_else(|| "GitHub вернул неподдерживаемую контрольную сумму.".to_string())?,
        None => {
            let sums_asset = release
                .assets
                .iter()
                .find(|candidate| candidate.name == "SHA256SUMS.txt")
                .ok_or_else(|| "В релизе отсутствует SHA256SUMS.txt.".to_string())?;
            validate_release_asset_url(&sums_asset.browser_download_url)?;
            let sums = client
                .get(&sums_asset.browser_download_url)
                .send()
                .and_then(reqwest::blocking::Response::error_for_status)
                .map_err(|error| format!("Не удалось загрузить SHA256SUMS.txt: {error}"))?
                .text()
                .map_err(|error| format!("Не удалось прочитать SHA256SUMS.txt: {error}"))?;
            parse_sha256_sums(&sums, asset_name)
                .ok_or_else(|| format!("Для {asset_name} нет SHA-256 в SHA256SUMS.txt."))?
        }
    };

    let version_dir = safe_version_component(&release.tag_name);
    let update_dir = std::env::temp_dir()
        .join("HertzTuneUpdate")
        .join(version_dir);
    fs::create_dir_all(&update_dir)
        .map_err(|error| format!("Не удалось создать временную папку обновления: {error}"))?;

    let payload_path = update_dir.join(asset_name);
    if payload_path.exists() {
        fs::remove_file(&payload_path)
            .map_err(|error| format!("Не удалось удалить старый файл обновления: {error}"))?;
    }

    download_and_verify(
        &client,
        &asset.browser_download_url,
        &payload_path,
        &expected_hash,
        asset.size,
    )?;

    let log_path = update_dir.join("HertzTune-Setup.log");
    let script_path = update_dir.join("apply-update.ps1");
    let script = build_helper_script(
        std::process::id(),
        &payload_path,
        &executable,
        &install_dir,
        &log_path,
        portable,
    );
    fs::write(&script_path, script)
        .map_err(|error| format!("Не удалось подготовить тихую установку: {error}"))?;

    if let Err(error) = spawn_helper(&script_path) {
        let _ = fs::remove_file(&script_path);
        let _ = fs::remove_file(&payload_path);
        return Err(format!("Не удалось запустить помощник обновления: {error}"));
    }

    Ok(UpdateResult::Restarting(format!(
        "Загружена HertzTune {}. Приложение закроется, обновление установится в тихом режиме и программа запустится снова.",
        release.tag_name
    )))
}

#[cfg(windows)]
fn validate_release_asset_url(url: &str) -> Result<(), String> {
    let allowed_prefix =
        "https://github.com/reikidod/HertzTune/releases/download/";
    if url.starts_with(allowed_prefix) {
        Ok(())
    } else {
        Err("GitHub вернул неожиданный адрес файла обновления.".into())
    }
}

fn parse_sha256_digest(value: &str) -> Option<String> {
    let (algorithm, digest) = value.split_once(':')?;
    if !algorithm.eq_ignore_ascii_case("sha256")
        || digest.len() != 64
        || !digest.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return None;
    }
    Some(digest.to_ascii_lowercase())
}

fn parse_sha256_sums(contents: &str, expected_name: &str) -> Option<String> {
    for line in contents.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        let mut fields = line.split_whitespace();
        let digest = fields.next()?;
        let file_name = fields.next()?.trim_start_matches('*');
        let basename = Path::new(file_name).file_name()?.to_str()?;

        if basename.eq_ignore_ascii_case(expected_name) {
            return parse_sha256_digest(&format!("sha256:{digest}"));
        }
    }
    None
}

#[cfg(windows)]
fn download_and_verify(
    client: &Client,
    url: &str,
    destination: &Path,
    expected_hash: &str,
    expected_size: u64,
) -> Result<(), String> {
    let result = (|| {
        let mut response = client
            .get(url)
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .map_err(|error| format!("Не удалось скачать обновление: {error}"))?;

        if response.content_length().is_some_and(|length| length > MAX_UPDATE_BYTES) {
            return Err("Сервер предлагает слишком большой файл обновления.".into());
        }

        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(destination)
            .map_err(|error| format!("Не удалось сохранить обновление: {error}"))?;
        let mut hasher = Sha256::new();
        let mut total = 0_u64;
        let mut buffer = [0_u8; 64 * 1024];

        loop {
            let count = response
                .read(&mut buffer)
                .map_err(|error| format!("Ошибка загрузки обновления: {error}"))?;
            if count == 0 {
                break;
            }

            total = total.saturating_add(count as u64);
            if total > MAX_UPDATE_BYTES {
                return Err("Файл обновления превысил допустимый размер.".into());
            }

            file.write_all(&buffer[..count])
                .map_err(|error| format!("Не удалось записать обновление: {error}"))?;
            hasher.update(&buffer[..count]);
        }

        file.sync_all()
            .map_err(|error| format!("Не удалось сохранить файл обновления: {error}"))?;

        if total != expected_size {
            return Err(format!(
                "Размер обновления не совпадает с релизом: ожидалось {expected_size}, получено {total}."
            ));
        }

        let actual_hash = hasher
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();

        if actual_hash != expected_hash {
            return Err("SHA-256 обновления не совпадает. Установка отменена.".into());
        }

        Ok(())
    })();

    if result.is_err() {
        let _ = fs::remove_file(destination);
    }
    result
}

#[cfg(windows)]
fn build_helper_script(
    parent_pid: u32,
    payload_path: &Path,
    target_exe: &Path,
    install_dir: &Path,
    log_path: &Path,
    portable: bool,
) -> String {
    let payload = ps_literal(payload_path);
    let target = ps_literal(target_exe);
    let directory = ps_literal(install_dir);
    let log = ps_literal(log_path);
    let mode = if portable { "portable" } else { "installer" };

    format!(
        r#"$ErrorActionPreference = 'Stop'
$ParentProcessId = {parent_pid}
$PayloadPath = '{payload}'
$TargetExe = '{target}'
$InstallDirectory = '{directory}'
$LogPath = '{log}'
$Mode = '{mode}'

# Дожидаемся полного завершения HertzTune, чтобы Windows освободила EXE.
while (Get-Process -Id $ParentProcessId -ErrorAction SilentlyContinue) {{
    Start-Sleep -Milliseconds 500
}}

$BackupExe = $TargetExe + '.update-backup-' + [Guid]::NewGuid().ToString('N')
$ExitCode = 1
try {{
    # SHA-256 was validated before the helper was spawned. Reject invalid Authenticode
    # signatures while allowing official builds which have not yet been code-signed.
    $Signature = Get-AuthenticodeSignature -LiteralPath $PayloadPath
    if ($Signature.Status -notin @('Valid', 'NotSigned')) {{
        throw "Подпись установщика/EXE недействительна: $($Signature.Status). Обновление отменено."
    }}

    if ($Mode -eq 'installer') {{
        # Preserve the current binary so a failed Inno Setup run can restore the old app.
        if (Test-Path -LiteralPath $TargetExe) {{
            Copy-Item -LiteralPath $TargetExe -Destination $BackupExe
        }}
        $Arguments = @(
            '/VERYSILENT',
            '/SUPPRESSMSGBOXES',
            '/NORESTART',
            '/SP-',
            '/CLOSEAPPLICATIONS',
            ('/DIR="' + $InstallDirectory + '"'),
            ('/LOG="' + $LogPath + '"')
        )
        $SetupProcess = Start-Process -FilePath $PayloadPath -ArgumentList $Arguments -Wait -PassThru -WindowStyle Hidden
        $ExitCode = $SetupProcess.ExitCode
    }}
    else {{
        # Portable: atomically replace only the executable; portable data is untouched.
        $StagedExe = Join-Path (Split-Path -Parent $TargetExe) '.HertzTune-update-staged.exe'
        Copy-Item -LiteralPath $PayloadPath -Destination $StagedExe -Force
        if (Test-Path -LiteralPath $TargetExe) {{
            [System.IO.File]::Replace($StagedExe, $TargetExe, $BackupExe, $true)
        }}
        else {{
            Move-Item -LiteralPath $StagedExe -Destination $TargetExe -Force
        }}
        $ExitCode = 0
    }}

    if ($ExitCode -ne 0) {{
        throw "Установщик завершился с кодом $ExitCode. Подробности: $LogPath"
    }}
    if (-not (Test-Path -LiteralPath $TargetExe)) {{
        throw 'После обновления исполняемый файл HertzTune не найден.'
    }}

    Start-Process -FilePath $TargetExe
    Start-Sleep -Seconds 2
    Remove-Item -LiteralPath $BackupExe -Force -ErrorAction SilentlyContinue
}}
catch {{
    $FailurePath = Join-Path $env:TEMP 'HertzTune-update-failed.txt'
    $_ | Out-String | Set-Content -LiteralPath $FailurePath -Encoding UTF8
    if (Test-Path -LiteralPath $BackupExe) {{
        Copy-Item -LiteralPath $BackupExe -Destination $TargetExe -Force
        Remove-Item -LiteralPath $BackupExe -Force -ErrorAction SilentlyContinue
    }}
    if (Test-Path -LiteralPath $TargetExe) {{
        Start-Process -FilePath $TargetExe -ErrorAction SilentlyContinue
    }}
}}

Start-Sleep -Seconds 2
Remove-Item -LiteralPath $PayloadPath -Force -ErrorAction SilentlyContinue
Remove-Item -LiteralPath $PSCommandPath -Force -ErrorAction SilentlyContinue
"#
    )
}

#[cfg(windows)]
fn ps_literal(path: &Path) -> String {
    path.to_string_lossy().replace('\'', "''")
}

#[cfg(windows)]
fn spawn_helper(script_path: &Path) -> Result<(), String> {
    use std::{
        os::windows::process::CommandExt,
        process::{Command, Stdio},
    };

    Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(script_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(0x0800_0000)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string())
}

#[cfg(windows)]
fn safe_version_component(tag: &str) -> String {
    tag.chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '.' {
                character
            } else {
                '_'
            }
        })
        .collect()
}

fn is_newer_version(current: &str, latest: &str) -> bool {
    fn parts(version: &str) -> Option<Vec<u64>> {
        let normalized = version.trim().trim_start_matches('v');
        let core = normalized.split_once('-').map_or(normalized, |(core, _)| core);
        let numbers = core
            .split('.')
            .map(str::parse::<u64>)
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        (!numbers.is_empty()).then_some(numbers)
    }

    let (Some(current), Some(latest)) = (parts(current), parts(latest)) else {
        return false;
    };

    let count = current.len().max(latest.len());
    (0..count)
        .map(|index| {
            (
                current.get(index).copied().unwrap_or(0),
                latest.get(index).copied().unwrap_or(0),
            )
        })
        .find_map(|(old, new)| (old != new).then_some(new > old))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::{is_newer_version, parse_sha256_digest, parse_sha256_sums};

    #[test]
    fn compares_release_versions_numerically() {
        assert!(is_newer_version("0.1.17", "v0.1.18"));
        assert!(!is_newer_version("0.1.17", "v0.1.17"));
        assert!(!is_newer_version("0.1.18", "v0.1.17"));
        assert!(is_newer_version("0.9.9", "1.0.0"));
    }

    #[test]
    fn parses_github_digest_format() {
        assert_eq!(
            parse_sha256_digest(&format!("sha256:{}", "a".repeat(64))),
            Some("a".repeat(64))
        );
        assert!(parse_sha256_digest("sha512:abcd").is_none());
    }

    #[test]
    fn finds_the_exact_asset_in_sha256_sums() {
        let sums = format!(
            "{}  HertzTune-Setup-x64.exe\n{} *hertztune-x86_64-pc-windows-msvc.exe\n",
            "a".repeat(64),
            "b".repeat(64)
        );
        assert_eq!(
            parse_sha256_sums(&sums, "HertzTune-Setup-x64.exe"),
            Some("a".repeat(64))
        );
        assert_eq!(
            parse_sha256_sums(&sums, "hertztune-x86_64-pc-windows-msvc.exe"),
            Some("b".repeat(64))
        );
        assert!(parse_sha256_sums(&sums, "missing.exe").is_none());
    }
}
