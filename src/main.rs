const WIRELESS_DEVICE_NAME: &str = "wlan0";

async fn shutdown(network_state: &providence::network::NetworkState) -> Result<(), String> {
    providence::network::shutdown(network_state)
        .await
        .map_err(|_| "Failed to shut down hardware".to_string())
}

#[tokio::main]
async fn main() -> Result<(), String> {
    let network_adapter_config = providence::configuration::WifiAdapterConfig {
        adapter_name: WIRELESS_DEVICE_NAME.to_string(),
    };
    let network_handle_for_shutdown =
        providence::network::NetworkState::new(&network_adapter_config)
            .await
            .map_err(|_| "Failed to get IWD handle".to_string())?;

    ctrlc::set_handler(move || {
        let res: Result<(), String> = tokio::runtime::Runtime::new()
            .unwrap()
            .block_on(shutdown(&network_handle_for_shutdown));
        std::process::exit(if res.is_ok() { 0 } else { 1 });
    })
    .expect("Error setting Ctrl-C handler");

    let network_handle = providence::network::NetworkState::new(&network_adapter_config)
        .await
        .map_err(|_| "Failed to get IWD handle".to_string())?;

    // first, ensure the device is in AP mode
    match providence::network::iwd_wrapper::get_device_mode(&network_handle.iwd_handle).await {
        Ok(iwdrs::modes::Mode::Ap) => println!("Device in AP mode already"),
        Ok(iwdrs::modes::Mode::Station) => {
            println!("Device in station mode. Switching to AP mode.");
            match providence::network::iwd_wrapper::set_device_mode(
                &network_handle.iwd_handle,
                iwdrs::modes::Mode::Ap,
            )
            .await
            {
                Ok(()) => println!("Done."),
                _ => return Err("Failed to switch to AP mode.".to_string()),
            }
        }
        _ => return Err("Failed to retrieve device mode.".to_string()),
    }

    // second, ensure the device is powered
    match providence::network::iwd_wrapper::get_device_powered(&network_handle.iwd_handle).await {
        Ok(true) => println!("Device already powered on."),
        Ok(false) => {
            println!("Device powered off. Powering on.");
            match providence::network::iwd_wrapper::set_device_powered(
                &network_handle.iwd_handle,
                true,
            )
            .await
            {
                Ok(()) => println!("Done."),
                _ => return Err("Failed to power on device.".to_string()),
            }
        }
        _ => return Err("Failed to retrieve device power state.".to_string()),
    }

    // after switching modes and power, we seem to need to reset the handle
    let mut network_handle = providence::network::NetworkState::new(&network_adapter_config)
        .await
        .map_err(|_| "Failed to get IWD handle".to_string())?;

    // now that the device is in AP mode, get the AP handle
    let access_point =
        providence::network::iwd_wrapper::get_first_access_point(&network_handle.iwd_handle)
            .await?;

    match access_point.start("bananya", "nyanyanya").await {
        Ok(()) => println!("AP started."),
        Err(_) => return Err("Failed to start AP".to_string()),
    }

    // TODO: remove this manual mode setting once we flip over to the full wrapper
    network_handle.mode = providence::network::Mode::AccessPoint;

    // TODO: spawn a task to repeatedly scan and collect network list
    match providence::network::scan_for_networks(&network_handle).await {
        Ok(networks) => {
            for network in networks {
                println!("{:?}", network);
            }
        }
        Err(_) => {
            shutdown(&network_handle).await?;
            return Err("Failed to scan for networks".to_string());
        }
    }

    // wait for a button press to tear down and exit
    println!("\nPress Enter to stop AP and exit...");
    let mut buffer = String::new();
    std::io::stdin()
        .read_line(&mut buffer)
        .expect("Failed to read line");

    return shutdown(&network_handle).await;
}
