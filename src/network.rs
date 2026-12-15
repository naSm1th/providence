// This file contains high-level network operations. It acts as a wrapper around lower-level
// operations contained in ap.rs (access point operations) and client.rs (wifi client operations).

mod ap;
mod client;
mod dhcp_server;
mod iwd_wrapper;
mod rtnetlink;

use crate::configuration;

pub enum Error {
    InvalidConfiguration,
    HardwareFailure,
    OperationFailure(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::result::Result<(), std::fmt::Error> {
        match self {
            Error::InvalidConfiguration => write!(f, "Invalid configuration"),
            Error::HardwareFailure => write!(f, "Hardware failure"),
            Error::OperationFailure(err_msg) => write!(f, "Operation failed: {}", err_msg),
        }
    }
}

pub enum Mode {
    Idle,
    AccessPoint,
    Client,
}

pub enum ClientState {
    Connected,
    Disconnected,
}

pub enum State {
    Idle,
    AccessPoint,
    Client(ClientState),
}

#[derive(Debug)]
pub struct NetworkResult {
    network_name: String,
    network_security: configuration::NetworkSecurityConfig,
    signal_strength: i16,
    is_connected: bool,
}

pub struct NetworkState {
    iwd_handle: crate::network::iwd_wrapper::IwdHandle,
    adapter_config: configuration::WifiAdapterConfig,
    mode: Mode,
    dhcpd_handle: Option<dhcp_server::DhcpServerHandle>,
}

impl NetworkState {
    pub async fn new(config: &configuration::WifiAdapterConfig) -> Result<Self, Error> {
        match crate::network::iwd_wrapper::get_iwd_connection_by_name(config.adapter_name.clone())
            .await
        {
            Ok(value) => Ok(Self {
                iwd_handle: value,
                adapter_config: config.clone(),
                mode: Mode::Idle,
                dhcpd_handle: None,
            }),
            Err(_) => Err(Error::InvalidConfiguration),
        }
    }

    pub async fn reinit(original: &mut Self) -> Result<(), Error> {
        let new = Self::new(&original.adapter_config).await?;
        original.iwd_handle = new.iwd_handle;
        Ok(())
    }
}

// attempt to start in client mode
// returns:
// - success - connected
// - success - not yet connected
// - error - no configuration/invalid
pub async fn client_start(
    network_handle: NetworkState,
    config: configuration::WifiClientConfig,
) -> Result<(), Error> {
    // TODO: implement client start
    Ok(())
}

// attempt to start in access point mode
// returns:
// - success - AP started
// - error - hardware failure?
pub async fn ap_start(
    network_handle: &mut NetworkState,
    config: &configuration::WifiApConfig,
) -> Result<(), Error> {
    // flush all IP addresses
    rtnetlink::flush_ip_addrs_on_iface(network_handle.adapter_config.adapter_name.clone())
        .await
        .map_err(Error::OperationFailure)?;

    // first, ensure the device is in AP mode
    match iwd_wrapper::get_device_mode(&network_handle.iwd_handle).await {
        Ok(iwdrs::modes::Mode::Ap) => println!("Device in AP mode already"),
        Ok(iwdrs::modes::Mode::Station) => {
            println!("Device in station mode. Switching to AP mode.");
            match iwd_wrapper::set_device_mode(&network_handle.iwd_handle, iwdrs::modes::Mode::Ap)
                .await
            {
                Ok(()) => println!("Done."),
                _ => {
                    return Err(Error::OperationFailure(
                        "Failed to switch to AP mode.".to_string(),
                    ));
                }
            }
        }
        _ => {
            return Err(Error::OperationFailure(
                "Failed to retrieve device mode.".to_string(),
            ));
        }
    }

    // second, ensure the device is powered
    match iwd_wrapper::get_device_powered(&network_handle.iwd_handle).await {
        Ok(true) => println!("Device already powered on."),
        Ok(false) => {
            println!("Device powered off. Powering on.");
            match iwd_wrapper::set_device_powered(&network_handle.iwd_handle, true).await {
                Ok(()) => println!("Done."),
                _ => {
                    return Err(Error::OperationFailure(
                        "Failed to power on device.".to_string(),
                    ));
                }
            }
        }
        _ => {
            return Err(Error::OperationFailure(
                "Failed to retrieve device power state.".to_string(),
            ));
        }
    }

    // after switching modes and power, we seem to need to reset the handle
    NetworkState::reinit(network_handle)
        .await
        .map_err(|_| Error::OperationFailure("Failed to get IWD handle".to_string()))?;

    // now that the device is in AP mode, get the AP handle
    let access_point = iwd_wrapper::get_first_access_point(&network_handle.iwd_handle)
        .await
        .map_err(Error::OperationFailure)?;

    match access_point
        .start(&config.network_name, &config.network_password)
        .await
    {
        Ok(()) => println!("AP started."),
        Err(_) => return Err(Error::OperationFailure("Failed to start AP".to_string())),
    }

    // set the mode in our network handl
    network_handle.mode = Mode::AccessPoint;

    // set the IP address on the local adapter
    rtnetlink::set_ip_addr_on_iface(
        network_handle.adapter_config.adapter_name.clone(),
        // std::net::IpAddr::V4(std::net::Ipv4Addr::new(192, 168, 120, 2)),
        config.network_ip_config.ip_addr,
        config.network_ip_config.subnet_mask,
    )
    .await
    .map_err(Error::OperationFailure)?;

    // start the DHCP server
    network_handle.dhcpd_handle = Some(
        dhcp_server::dhcp_server_start(
            config.network_ip_config.ip_addr,
            config.network_ip_config.subnet_mask,
            config.network_ip_config.pool_start,
            config.network_ip_config.pool_end,
            7200,
        )
        .await
        .map_err(Error::OperationFailure)?,
    );

    Ok(())
}

// shutdown access point or client
pub async fn shutdown(network_handle: &mut NetworkState) -> Result<(), Error> {
    if let Some(dhcpd_handle) = &network_handle.dhcpd_handle {
        dhcp_server::dhcp_server_stop(dhcpd_handle)
            .await
            .map_err(Error::OperationFailure)?;
    }
    rtnetlink::flush_ip_addrs_on_iface(network_handle.adapter_config.adapter_name.clone())
        .await
        .map_err(Error::OperationFailure)?;
    iwd_wrapper::stop_device(&network_handle.iwd_handle)
        .await
        .map_err(Error::OperationFailure)
        .map(|_| {
            network_handle.mode = Mode::AccessPoint;
        })
}

// scan for network (async blocks)
pub async fn scan_for_networks(network_handle: &NetworkState) -> Result<Vec<NetworkResult>, Error> {
    match network_handle.mode {
        Mode::AccessPoint => {
            let access_point = iwd_wrapper::get_first_access_point(&network_handle.iwd_handle)
                .await
                .map_err(Error::OperationFailure)?;
            let raw_networks = iwd_wrapper::access_point_scan_for_networks(&access_point)
                .await
                .map_err(Error::OperationFailure)?
                .iter()
                .filter_map(|network| {
                    if let Some(int_strength) = network["SignalStrength"]
                        .split(" ")
                        .nth(1)
                        .and_then(|val| val.parse::<i16>().ok())
                        && let Some(security_type) = match network["Type"]
                            .trim()
                            .trim_matches('"')
                            .to_lowercase()
                            .as_str()
                        {
                            "psk" => Some(configuration::NetworkSecurityConfig::Psk {
                                password: "".to_string(),
                            }),
                            "open" => Some(configuration::NetworkSecurityConfig::Open),
                            _ => None,
                        }
                    {
                        return Some(NetworkResult {
                            network_name: network["Name"].clone().trim_matches('"').to_string(),
                            network_security: security_type,
                            signal_strength: int_strength,
                            is_connected: false,
                        });
                    }
                    None
                })
                .collect();
            Ok(raw_networks)
        }
        Mode::Client => {
            // TODO: implement this
            Ok(vec![])
        }
        Mode::Idle => Err(Error::InvalidConfiguration),
    }
}

// attempt connection to network
// returns:
// - success - connected to network
// - error - failed to connect
pub async fn attempt_connection(
    network_handle: NetworkState,
    network: configuration::WifiClientConfig,
) -> Result<(), Error> {
    // TODO: implement client connection
    Ok(())
}

// get current operating mode and state
pub async fn get_state(network_handle: NetworkState) -> Result<State, Error> {
    match network_handle.mode {
        Mode::Idle => Ok(State::Idle),
        Mode::AccessPoint => Ok(State::AccessPoint),
        Mode::Client => {
            // client mode requires that we get the connection state
            // TODO: implement this
            Ok(State::Client(ClientState::Disconnected))
        }
    }
}
