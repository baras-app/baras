use tauri::command;

/// Linux uses the XDG Desktop Portal (OpenURI) for immutable distros and sandboxes, falling back
/// to tauri-plugin-opener.
#[command]
pub async fn open_url(url: String) -> Result<(), String> {
    let url = match reqwest::Url::parse(url.trim()) {
        Ok(parsed) if matches!(parsed.scheme(), "http" | "https") => String::from(parsed),
        _ => return Err(format!("Refusing to open a non-web link: {url}")),
    };

    #[cfg(target_os = "linux")]
    {
        match open_url_via_portal(&url).await {
            Ok(_) => {
                tracing::debug!("Opened URL via XDG portal: {}", url);
                return Ok(());
            }
            Err(e) => {
                tracing::warn!(
                    "Failed to open URL via portal ({}), falling back to opener plugin: {}",
                    e,
                    url
                );
            }
        }
    }

    tauri::async_runtime::spawn(async move {
        if let Err(e) = tauri_plugin_opener::open_url(url.clone(), None::<&str>) {
            tracing::error!("Failed to open URL with opener plugin: {} - {}", url, e);
        }
    });

    Ok(())
}

#[cfg(target_os = "linux")]
async fn open_url_via_portal(url: &str) -> Result<(), ashpd::Error> {
    use ashpd::desktop::open_uri::OpenFileRequest;

    let uri = ashpd::Uri::parse(url).map_err(|_| ashpd::Error::Response(ashpd::desktop::ResponseError::Other))?;

    OpenFileRequest::default().send_uri(&uri).await?;

    Ok(())
}
