// This file containers helper functions that wrap iwd_rs for convenience.

#[derive(Debug)]
pub struct IwdHandle {
    iwd_session: iwdrs::session::Session,
    device: iwdrs::device::Device,
    adapter: iwdrs::adapter::Adapter,
}

pub async fn get_iwd_connection_by_name(
    device_name: impl Into<String>,
) -> Result<IwdHandle, String> {
    let iwd_session = match iwdrs::session::Session::new().await {
        Ok(session) => Ok(session),
        _ => Err("Could not get IWD session".to_string()),
    }?;
    let device = get_device_by_name(&iwd_session, device_name).await?;
    let adapter = get_adapter_from_device(&device).await?;

    Ok(IwdHandle {
        iwd_session,
        device,
        adapter,
    })
}

pub async fn print_device_info(handle: &IwdHandle) {
    println!(
        "Modes support by adapter {} (for device {}): {}",
        handle.adapter.name().await.unwrap(),
        handle.device.name().await.unwrap(),
        handle.adapter.supported_modes().await.unwrap().join(", ")
    );
}

async fn get_device_by_name(
    session: &iwdrs::session::Session,
    name: impl Into<String>,
) -> Result<iwdrs::device::Device, String> {
    let name_string = name.into();
    let devices: Vec<iwdrs::device::Device> = session.devices().await.unwrap();
    let device_option: std::option::Option<&iwdrs::device::Device> =
        futures::future::join_all(devices.iter().map(|dev: &iwdrs::device::Device| {
            let value = name_string.clone();
            async move { (dev, dev.name().await.unwrap().eq(&value)) }
        }))
        .await
        .into_iter()
        .filter_map(|(dev, valid)| if valid { Some(dev) } else { None })
        .collect::<Vec<&iwdrs::device::Device>>()
        .first()
        .map(|dev| &**dev);

    let device = match device_option {
        Some(device) => device,
        _ => return Err(format!("Could not find device {}", name_string)),
    };

    Ok(device.clone())
}

async fn get_adapter_from_device(
    device: &iwdrs::device::Device,
) -> Result<iwdrs::adapter::Adapter, String> {
    match device.adapter().await {
        Ok(adapter) => Ok(adapter),
        _ => Err("Could not get adapter".to_string()),
    }
}

pub async fn get_device_mode(handle: &IwdHandle) -> Result<iwdrs::modes::Mode, String> {
    match handle.device.get_mode().await {
        Ok(mode) => Ok(mode),
        _ => Err("Could not retrieve device mode.".to_string()),
    }
}

pub async fn set_device_mode(handle: &IwdHandle, mode: iwdrs::modes::Mode) -> Result<(), String> {
    handle
        .device
        .set_mode(mode)
        .await
        .map_err(|_| "Could not switch to AP mode.".to_string())
}

pub async fn stop_device(handle: &IwdHandle) -> Result<(), String> {
    match get_device_mode(handle).await? {
        iwdrs::modes::Mode::Ap => {
            let access_points = handle
                .iwd_session
                .access_points()
                .await
                .map_err(|_| "Could not get list of APs")?;

            for ap in access_points {
                ap.stop().await.map_err(|_| "Failed to stop AP")?;
            }
            Ok(())
        }
        iwdrs::modes::Mode::Station => {
            let stations = handle
                .iwd_session
                .stations()
                .await
                .map_err(|_| "Could not get list of stations")?;

            for station in stations {
                station
                    .disconnect()
                    .await
                    .map_err(|_| "Failed to stop station")?;
            }
            Ok(())
        }
    }
}

pub async fn get_device_powered(handle: &IwdHandle) -> Result<bool, String> {
    handle
        .device
        .is_powered()
        .await
        .map_err(|_| "Could not retrieve device power state".to_string())
}

pub async fn set_device_powered(handle: &IwdHandle, is_powered: bool) -> Result<(), String> {
    handle
        .device
        .set_power(is_powered)
        .await
        .map_err(|_| "Could not set device power state".to_string())
}

pub async fn get_access_points(
    handle: &IwdHandle,
) -> Result<Vec<iwdrs::access_point::AccessPoint>, String> {
    handle
        .iwd_session
        .access_points()
        .await
        .map_err(|_| "Could not get list of access points".to_string())
}

pub async fn get_first_access_point(
    handle: &IwdHandle,
) -> Result<iwdrs::access_point::AccessPoint, String> {
    // do this in a loop because this seems to take a while
    loop {
        let access_points = get_access_points(&handle).await?;
        if let Some(ap) = access_points.first() {
            break Ok(ap.clone());
        }
        tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
    }
}

pub async fn access_point_scan_for_networks(
    access_point: &iwdrs::access_point::AccessPoint,
) -> Result<Vec<String>, String> {
    access_point
        .scan()
        .await
        .map_err(|_| "Failed to start scan".to_string())?;

    while access_point.is_scanning().await.unwrap_or(true) {
        tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
    }

    match access_point.networks().await {
        Ok(value) => Ok(value
            .iter()
            .map(|network| format!("{:?}", network))
            .collect()),
        Err(_) => Err("Failed to get list of networks".to_string()),
    }
}

pub async fn client_scan_for_networks(
    client: &iwdrs::station::Station,
) -> Result<Vec<String>, String> {
    client
        .scan()
        .await
        .map_err(|_| "Failed to start scan".to_string())?;

    while client.is_scanning().await.unwrap_or(true) {
        tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
    }

    match client.discovered_networks().await {
        Ok(value) => Ok(value
            .iter()
            .map(|network| format!("{:?}: {}", network.0, network.1))
            .collect()),
        Err(_) => Err("Failed to get list of networks".to_string()),
    }
}
