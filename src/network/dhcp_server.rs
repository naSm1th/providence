// This file contains wrappers for leasehund DHCP server

pub struct DhcpServerHandle {
    dhcp_server_task: tokio::task::JoinHandle<Result<(), String>>,
}

async fn run_dhcp_server(
    mut server: leasehund::DhcpServer,
    socket: tokio::net::UdpSocket,
) -> Result<(), String> {
    let mut buf = [0u8; 1024];

    // start time of the program
    let start_time = std::time::Instant::now();

    loop {
        // receive from socket
        let (len, _addr) = match socket
            .recv_from(&mut buf)
            .await
            .map_err(|e| format!("Failed to receive from socket: {:?}", e))
        {
            Ok(val) => val,
            Err(e) => {
                println!("{}", e);
                return Err(e.to_string());
            }
        };

        // get current timestamp
        let current_time_ms: u64 = start_time.elapsed().as_millis() as u64;

        // process contents
        let outcome = server.handle_packet(&buf[..len], current_time_ms, |_mac, _event| true);

        // send response
        if let Some(reply) = &outcome.reply {
            match socket
                .send_to(reply.bytes(), reply.destination())
                .await
                .map_err(|e| format!("Failed to send to socket: {:?}", e))
            {
                Ok(val) => val,
                Err(e) => {
                    println!("{}", e);
                    return Err(e.to_string());
                }
            };
        }
    }
}

pub async fn dhcp_server_start(
    ip_addr: core::net::Ipv4Addr,
    subnet_mask: core::net::Ipv4Addr,
    pool_start: core::net::Ipv4Addr,
    pool_end: core::net::Ipv4Addr,
    lease_time_seconds: u32,
) -> Result<DhcpServerHandle, String> {
    // convert config to leasehund config
    let config = leasehund::DhcpConfigBuilder::<4>::new()
        .server_ip(ip_addr)
        .subnet_mask(subnet_mask)
        .router(ip_addr)
        .add_dns_server(ip_addr)
        .ip_pool(pool_start, pool_end)
        .lease_time(lease_time_seconds)
        .build();

    // validate the config
    config
        .validate()
        .map_err(|e| format!("Invalid DHCP server configuration: {:?}", e))?;

    // create the leasehund server
    let server: leasehund::DhcpServer<32, 4> = leasehund::DhcpServer::with_config(config);

    // create the UDP socket
    let socket = tokio::net::UdpSocket::bind("0.0.0.0:67")
        .await
        .map_err(|_| "Cannot bind to port 67".to_string())?;

    // enable sending to broadcast addresses (sets SO_BROADCAST)
    socket
        .set_broadcast(true)
        .map_err(|_| "Failed to set SO_BROADCAST".to_string())?;

    let handle = DhcpServerHandle {
        dhcp_server_task: tokio::task::spawn(run_dhcp_server(server, socket)),
    };
    Ok(handle)
}

pub async fn dhcp_server_stop(handle: &DhcpServerHandle) -> Result<(), String> {
    handle.dhcp_server_task.abort();
    Ok(())
}
