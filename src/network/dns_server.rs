// This file contains wrapper for the hickory DNS server.
// It is used to direct all DNS queries to us (to our HTTP server) to trigger a captive-portal-like redirect.

struct RedirectHandler {
    ip_addr: std::net::Ipv4Addr,
}

impl RedirectHandler {
    fn new(ip_addr: std::net::Ipv4Addr) -> RedirectHandler {
        Self { ip_addr }
    }
}

#[async_trait::async_trait]
impl hickory_server::server::RequestHandler for RedirectHandler {
    async fn handle_request<
        R: hickory_server::server::ResponseHandler,
        T: hickory_net::runtime::Time,
    >(
        &self,
        request: &hickory_server::server::Request,
        mut response_handle: R,
    ) -> hickory_server::server::ResponseInfo {
        let builder =
            hickory_server::zone_handler::MessageResponseBuilder::from_message_request(request);
        let mut metadata = hickory_proto::op::Metadata::response_from_request(&request.metadata);
        let Ok(request_info) = request.request_info() else {
            // Wrong number of queries
            let response =
                builder.error_msg(&request.metadata, hickory_proto::op::ResponseCode::FormErr);
            return match response_handle.send_response(response).await {
                Ok(r) => r,
                Err(_) => {
                    let mut metadata = hickory_proto::op::Metadata::new(
                        request.metadata.id,
                        hickory_proto::op::MessageType::Response,
                        request.metadata.op_code,
                    );
                    metadata.response_code = hickory_proto::op::ResponseCode::ServFail;
                    let header = hickory_server::proto::op::Header {
                        metadata,
                        counts: hickory_proto::op::HeaderCounts::default(),
                    };
                    header.into()
                }
            };
        };

        // Only handle standard queries
        if request.metadata.message_type != hickory_proto::op::MessageType::Query
            || request.metadata.op_code != hickory_proto::op::OpCode::Query
        {
            metadata.response_code = hickory_proto::op::ResponseCode::NotImp;
            let response = builder.build_no_records(metadata);
            return match response_handle.send_response(response).await {
                Ok(r) => r,
                Err(_) => {
                    let mut metadata = hickory_proto::op::Metadata::new(
                        request.metadata.id,
                        hickory_proto::op::MessageType::Response,
                        request.metadata.op_code,
                    );
                    metadata.response_code = hickory_proto::op::ResponseCode::ServFail;
                    let header = hickory_server::proto::op::Header {
                        metadata,
                        counts: hickory_proto::op::HeaderCounts::default(),
                    };
                    header.into()
                }
            };
        }

        let query = request_info.query;
        let mut records = Vec::new();

        // Return our IP address for any A record lookup
        if query.query_type() == hickory_proto::rr::RecordType::A {
            let record = hickory_proto::rr::Record::from_rdata(
                query.name().into(),
                60, // TTL in seconds
                hickory_proto::rr::RData::A(hickory_proto::rr::rdata::A(self.ip_addr)),
            );
            records.push(record);
        }

        let response = builder.build(metadata, records.iter(), &[], &[], &[]);
        return match response_handle.send_response(response).await {
            Ok(r) => r,
            Err(_) => {
                let mut metadata = hickory_proto::op::Metadata::new(
                    request.metadata.id,
                    hickory_proto::op::MessageType::Response,
                    request.metadata.op_code,
                );
                metadata.response_code = hickory_proto::op::ResponseCode::ServFail;
                let header = hickory_server::proto::op::Header {
                    metadata,
                    counts: hickory_proto::op::HeaderCounts::default(),
                };
                header.into()
            }
        };
    }
}

pub struct DnsServerHandle {
    server: hickory_server::server::Server<RedirectHandler>,
}

// start DNS server
pub async fn start_dns_server(ip_addr: std::net::Ipv4Addr) -> Result<DnsServerHandle, String> {
    let handler = RedirectHandler::new(ip_addr);
    let socket = tokio::net::UdpSocket::bind((ip_addr, 53))
        .await
        .map_err(|_| "Failed to bind DNS socket".to_string())?;
    let mut server = hickory_server::Server::new(handler);
    server.register_socket(socket);
    Ok(DnsServerHandle { server })
}

// stop DNS server
pub async fn stop_dns_server(handle: &mut DnsServerHandle) -> Result<(), String> {
    handle
        .server
        .shutdown_gracefully()
        .await
        .map_err(|_| "Failed to shutdown dns server".to_string())
}
