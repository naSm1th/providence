const WIRELESS_DEVICE_NAME: &str = "wlan0";

async fn shutdown(iwd_handle: &providence::network::iwd_wrapper::IwdHandle) -> Result<(), String> {
    providence::network::iwd_wrapper::stop_device(iwd_handle).await
}

#[tokio::main]
async fn main() -> Result<(), String> {
    let iwd_handle_for_shutdown =
        providence::network::iwd_wrapper::get_iwd_connection_by_name(WIRELESS_DEVICE_NAME).await?;

    ctrlc::set_handler(move || {
        let res: Result<(), String> =
            tokio::runtime::Handle::current().block_on(shutdown(&iwd_handle_for_shutdown));
        std::process::exit(if res.is_ok() { 0 } else { 1 });
    })
    .expect("Error setting Ctrl-C handler");

    let iwd_handle =
        providence::network::iwd_wrapper::get_iwd_connection_by_name(WIRELESS_DEVICE_NAME).await?;

    // first, ensure the device is in AP mode
    match providence::network::iwd_wrapper::get_device_mode(&iwd_handle).await {
        Ok(iwdrs::modes::Mode::Ap) => println!("Device in AP mode already"),
        Ok(iwdrs::modes::Mode::Station) => {
            println!("Device in station mode. Switching to AP mode.");
            match providence::network::iwd_wrapper::set_device_mode(
                &iwd_handle,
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
    match providence::network::iwd_wrapper::get_device_powered(&iwd_handle).await {
        Ok(true) => println!("Device already powered on."),
        Ok(false) => {
            println!("Device powered off. Powering on.");
            match providence::network::iwd_wrapper::set_device_powered(&iwd_handle, true).await {
                Ok(()) => println!("Done."),
                _ => return Err("Failed to power on device.".to_string()),
            }
        }
        _ => return Err("Failed to retrieve device power state.".to_string()),
    }

    // now that the device is in AP mode, get the AP handle
    let access_point =
        providence::network::iwd_wrapper::get_first_access_point(&iwd_handle).await?;

    match access_point.start("bananya", "nyanyanya").await {
        Ok(()) => println!("AP started."),
        Err(_) => return Err("Failed to start AP".to_string()),
    }

    // TODO: spawn a task to repeatedly scan and collect network list
    match providence::network::iwd_wrapper::access_point_scan_for_networks(&access_point).await {
        Ok(networks) => {
            for network in networks {
                println!("{:?}", network);
            }
        }
        Err(error) => {
            shutdown(&iwd_handle).await?;
            return Err(error);
        }
    }

    // wait for a button press to tear down and exit
    println!("\nPress Enter to stop AP and exit...");
    let mut buffer = String::new();
    std::io::stdin()
        .read_line(&mut buffer)
        .expect("Failed to read line");

    return shutdown(&iwd_handle).await;
}
