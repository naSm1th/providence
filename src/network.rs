// This file contains high-level network operations. It acts as a wrapper around lower-level
// operations contained in ap.rs (access point operations) and client.rs (wifi client operations).

mod dhcp_server;
mod dns_server;
mod rtnetlink;
mod wpa_supplicant;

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
    adapter_config: configuration::WifiAdapterConfig,
    mode: Mode,
    dhcpd_handle: Option<dhcp_server::DhcpServerHandle>,
    dns_handle: Option<dns_server::DnsServerHandle>,
    daemon_handle: wpa_supplicant::Handle,
}

impl NetworkState {
    pub async fn new(config: &configuration::WifiAdapterConfig) -> Result<Self, Error> {
        let daemon_handle = wpa_supplicant::connect_to_daemon("/var/run/wpa_supplicant/wlan0")
            .await
            .map_err(Error::OperationFailure)?;
        Ok({
            NetworkState {
                adapter_config: config.clone(),
                mode: Mode::Idle,
                dhcpd_handle: None,
                dns_handle: None,
                daemon_handle,
            }
        })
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
    println!("Flushing IP addrs");
    rtnetlink::flush_ip_addrs_on_iface(network_handle.adapter_config.adapter_name.clone())
        .await
        .map_err(Error::OperationFailure)?;
    println!("Done.");

    // start AP
    println!("Starting AP");
    wpa_supplicant::start_ap(&mut network_handle.daemon_handle, config)
        .await
        .map_err(Error::OperationFailure)?;
    println!("AP started");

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

    // start the DNS server
    network_handle.dns_handle = Some(
        dns_server::start_dns_server(config.network_ip_config.ip_addr)
            .await
            .map_err(Error::OperationFailure)?,
    );

    Ok(())
}

// shutdown access point or client
pub async fn shutdown(network_handle: &mut NetworkState) -> Result<(), Error> {
    if let Some(dns_handle) = &mut network_handle.dns_handle {
        dns_server::stop_dns_server(dns_handle)
            .await
            .map_err(Error::OperationFailure)?;
        network_handle.dns_handle = None;
    }
    if let Some(dhcpd_handle) = &network_handle.dhcpd_handle {
        dhcp_server::dhcp_server_stop(dhcpd_handle)
            .await
            .map_err(Error::OperationFailure)?;
        network_handle.dhcpd_handle = None;
    }
    rtnetlink::flush_ip_addrs_on_iface(network_handle.adapter_config.adapter_name.clone())
        .await
        .map_err(Error::OperationFailure)?;

    // shutdown station or ap here
    match wpa_supplicant::get_operating_state(&network_handle.daemon_handle) {
        wpa_supplicant::OperatingState::Disconnected => {
            // do nothing :)
        }
        wpa_supplicant::OperatingState::Idle => {
            // disconnect
            wpa_supplicant::disconnect_from_daemon(&mut network_handle.daemon_handle)
                .await
                .map_err(Error::OperationFailure)?;
        }
        wpa_supplicant::OperatingState::Ap => {
            // stop ap
            wpa_supplicant::stop_ap(&mut network_handle.daemon_handle)
                .await
                .map_err(Error::OperationFailure)?;
            // disconnect
            wpa_supplicant::disconnect_from_daemon(&mut network_handle.daemon_handle)
                .await
                .map_err(Error::OperationFailure)?;
        }
        wpa_supplicant::OperatingState::StationConnected => {
            // stop station
            // TODO: implement me
            // disconnect
            wpa_supplicant::disconnect_from_daemon(&mut network_handle.daemon_handle)
                .await
                .map_err(Error::OperationFailure)?;
        }
        wpa_supplicant::OperatingState::StationDisconnected => {
            // stop station
            // TODO: implement me
            // disconnect
            wpa_supplicant::disconnect_from_daemon(&mut network_handle.daemon_handle)
                .await
                .map_err(Error::OperationFailure)?;
        }
    }

    Ok(())
}

// scan for network (async blocks)
pub async fn scan_for_networks(network_handle: &NetworkState) -> Result<Vec<NetworkResult>, Error> {
    match network_handle.mode {
        Mode::Idle => Err(Error::InvalidConfiguration),
        _ => Ok(
            wpa_supplicant::scan_for_networks(&network_handle.daemon_handle)
                .await
                .map_err(Error::OperationFailure)?
                .iter()
                .filter_map(|scan_result| {
                    let network_security = match &scan_result.flags {
                        // EAP = enterprise (username/password); we don't do that here
                        f if f.contains("EAP") => None,
                        // OWE = enhanced open (with encryption); we parse early to catch before the WPA2 check below
                        f if f.contains("OWE") => Some(configuration::NetworkSecurityConfig::Open),
                        // WPA3 and WPA3/WPA2 transition are both treated as WPA3
                        f if f.contains("SAE") => {
                            Some(configuration::NetworkSecurityConfig::Wpa3Psk {
                                password: "".to_string(),
                            })
                        }
                        // true WPA2
                        f if f.contains("WPA2") => {
                            Some(configuration::NetworkSecurityConfig::Wpa2Psk {
                                password: "".to_string(),
                            })
                        }
                        // true WPA[1]
                        f if f.contains("WPA") => {
                            Some(configuration::NetworkSecurityConfig::WpaPsk {
                                password: "".to_string(),
                            })
                        }
                        // now we assume that everything is open
                        _ => Some(configuration::NetworkSecurityConfig::Open),
                    };

                    network_security.map(|security| NetworkResult {
                        network_name: scan_result.name.clone(),
                        network_security: security,
                        signal_strength: scan_result.signal as i16 * 10,
                        is_connected: false,
                    })
                })
                .collect(),
        ),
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
