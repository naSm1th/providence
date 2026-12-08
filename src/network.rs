// This file contains high-level network operations. It acts as a wrapper around lower-level
// operations contained in ap.rs (access point operations) and client.rs (wifi client operations).

mod ap;
mod dhcp_server;
mod rtnetlink;
mod station;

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
}

impl NetworkState {
    pub async fn new(config: &configuration::WifiAdapterConfig) -> Result<Self, Error> {
        Ok({
            NetworkState {
                adapter_config: config.clone(),
                mode: Mode::Idle,
                dhcpd_handle: None,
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
    rtnetlink::flush_ip_addrs_on_iface(network_handle.adapter_config.adapter_name.clone())
        .await
        .map_err(Error::OperationFailure)?;

    // TODO: start AP here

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

    // TODO: stop AP or station here
    Ok(())
}

// scan for network (async blocks)
pub async fn scan_for_networks(network_handle: &NetworkState) -> Result<Vec<NetworkResult>, Error> {
    match network_handle.mode {
        Mode::AccessPoint => {
            // TODO: implement this
            Ok(vec![])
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
