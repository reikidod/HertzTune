use self_update::backends::github::Update;

pub fn install_latest() -> Result<String, String> {
    let updater = Update::configure()
        .repo_owner("reikidod")
        .repo_name("HertzTune")
        .bin_name("hertztune")
        .current_version(env!("CARGO_PKG_VERSION"))
        .show_download_progress(false)
        .show_output(false)
        .no_confirm(true)
        .checksum_from_asset("SHA256SUMS.txt")
        .build()
        .map_err(|error| format!("Не удалось подготовить обновление: {error}"))?;
    let status = updater
        .update()
        .map_err(|error| format!("Не удалось установить обновление: {error}"))?;
    Ok(format!(
        "Обновление: {status}. Перезапустите приложение, если установлена новая версия."
    ))
}
