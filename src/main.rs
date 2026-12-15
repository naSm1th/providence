const WIRELESS_DEVICE_NAME: &str = "wlan0";

async fn shutdown(network_state: &mut providence::network::NetworkState) -> Result<(), String> {
    providence::network::shutdown(network_state)
        .await
        .map_err(|e| format!("Failed to shut down hardware: {}", e))
}

async fn run_providence(
    network_handle: &mut providence::network::NetworkState,
) -> Result<(), String> {
    let ap_config = providence::configuration::WifiApConfig {
        network_name: "bananya".to_string(),
        network_password: "nyanyanya".to_string(),
        network_ip_config: providence::configuration::ApIpConfig {
            ip_addr: "192.168.24.1".parse::<std::net::Ipv4Addr>().unwrap(),
            subnet_mask: "255.255.255.0".parse::<std::net::Ipv4Addr>().unwrap(),
            pool_start: "192.168.24.2".parse::<std::net::Ipv4Addr>().unwrap(),
            pool_end: "192.168.24.200".parse::<std::net::Ipv4Addr>().unwrap(),
        },
    };

    println!("Starting AP...");
    providence::network::ap_start(network_handle, &ap_config)
        .await
        .map_err(|e| format!("Failed to start AP: {}", e))?;
    println!("done");

    // TODO: spawn a task to repeatedly scan and collect network list
    match providence::network::scan_for_networks(network_handle).await {
        Ok(networks) => {
            for network in networks {
                println!("{:?}", network);
            }
        }
        Err(_) => {
            shutdown(network_handle).await?;
            return Err("Failed to scan for networks".to_string());
        }
    }

    // wait for a button press to tear down and exit
    println!("\nPress Enter to stop AP and exit...");
    let mut buffer = String::new();
    std::io::stdin()
        .read_line(&mut buffer)
        .expect("Failed to read line");

    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), String> {
    simple_logger::SimpleLogger::new()
        .with_level(log::LevelFilter::Info)
        .init()
        .unwrap();

    println!("Providence: starting.");
    let network_adapter_config = providence::configuration::WifiAdapterConfig {
        adapter_name: WIRELESS_DEVICE_NAME.to_string(),
    };

    println!("Getting network handle...");
    let mut network_handle = providence::network::NetworkState::new(&network_adapter_config)
        .await
        .map_err(|_| "Failed to get IWD handle".to_string())?;
    println!("Done.");

    // ctrlc::set_handler(move || {
    //     let res: Result<(), String> = tokio::runtime::Runtime::new()
    //         .unwrap()
    //         .block_on(shutdown(&mut network_handle));
    //     std::process::exit(if res.is_ok() { 0 } else { 1 });
    // })
    // .expect("Error setting Ctrl-C handler");

    println!("Running main program");
    let run_result = run_providence(&mut network_handle).await;
    println!("Done running main program");

    println!("Shutting down");
    let shutdown_result = shutdown(&mut network_handle).await;
    println!("Finished shutting down");

    // we return the run result if error; else the shutdown result
    run_result.as_ref()?;
    shutdown_result
}
