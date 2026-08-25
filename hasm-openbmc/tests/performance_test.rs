//! Hardware-in-the-loop performance measurements.
//!
//! The ignored tests require the STM32 board and lab network. Run them through
//! `cargo test-performance`; the ordinary host suite only exercises the
//! deterministic frame/statistics helpers below.

use hasm_openbmc::consts::PERFORMANCE_PORT;
use std::{
    env,
    io::{self, Read, Write},
    net::{IpAddr, SocketAddr, TcpStream},
    time::{Duration, Instant},
};

const REQUEST_MAGIC: [u8; 4] = *b"HSP1";
const RESPONSE_MAGIC: [u8; 4] = *b"HSR1";
const MAX_PAYLOAD_LEN: usize = 256;

#[derive(Debug)]
struct SerialMeasurement {
    sequence: u32,
    uart_rtt: Duration,
    payload: Vec<u8>,
}

#[derive(Debug)]
struct Summary {
    min: Duration,
    median: Duration,
    p95: Duration,
    p99: Duration,
    max: Duration,
}

fn env_usize(name: &str, default: usize) -> usize {
    env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|value| *value > 0)
        .unwrap_or(default)
}

fn socket_addr(host_var: &str, default_host: &str, default_port: u16) -> SocketAddr {
    let host = env::var(host_var).unwrap_or_else(|_| default_host.to_owned());
    let port = env::var(format!("{host_var}_PORT"))
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(default_port);
    SocketAddr::new(
        host.parse::<IpAddr>().expect("host must be an IP address"),
        port,
    )
}

fn connect(addr: SocketAddr) -> TcpStream {
    let timeout = Duration::from_secs(2);
    let stream = TcpStream::connect_timeout(&addr, timeout)
        .unwrap_or_else(|error| panic!("failed to connect to {addr}: {error}"));
    stream.set_read_timeout(Some(timeout)).unwrap();
    stream.set_write_timeout(Some(timeout)).unwrap();
    stream
}

fn serial_request(sequence: u32, payload: &[u8]) -> Vec<u8> {
    assert!(!payload.is_empty(), "payload must not be empty");
    assert!(payload.len() <= MAX_PAYLOAD_LEN, "payload is too large");
    let mut request = Vec::with_capacity(10 + payload.len());
    request.extend_from_slice(&REQUEST_MAGIC);
    request.extend_from_slice(&sequence.to_be_bytes());
    request.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    request.extend_from_slice(payload);
    request
}

fn read_serial_response(stream: &mut TcpStream) -> SerialMeasurement {
    let mut header = [0u8; 18];
    stream
        .read_exact(&mut header)
        .expect("read serial response header");
    assert_eq!(header[0..4], RESPONSE_MAGIC, "bad serial response magic");

    let sequence = u32::from_be_bytes(header[4..8].try_into().unwrap());
    let uart_rtt_us = u64::from_be_bytes(header[8..16].try_into().unwrap());
    let payload_len = u16::from_be_bytes(header[16..18].try_into().unwrap()) as usize;
    assert!(
        payload_len <= MAX_PAYLOAD_LEN,
        "response payload is too large"
    );

    let mut payload = vec![0u8; payload_len];
    stream
        .read_exact(&mut payload)
        .expect("read serial response payload");
    SerialMeasurement {
        sequence,
        uart_rtt: Duration::from_micros(uart_rtt_us),
        payload,
    }
}

fn percentile(sorted: &[Duration], percent: usize) -> Duration {
    assert!(!sorted.is_empty());
    let rank = (percent * sorted.len()).div_ceil(100).max(1);
    sorted[rank - 1]
}

fn summarize(samples: &[Duration]) -> Summary {
    assert!(!samples.is_empty());
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    Summary {
        min: sorted[0],
        median: percentile(&sorted, 50),
        p95: percentile(&sorted, 95),
        p99: percentile(&sorted, 99),
        max: *sorted.last().unwrap(),
    }
}

fn print_summary(label: &str, samples: &[Duration]) {
    let summary = summarize(samples);
    println!(
        "{label}: n={}, min={:?}, median={:?}, p95={:?}, p99={:?}, max={:?}",
        samples.len(),
        summary.min,
        summary.median,
        summary.p95,
        summary.p99,
        summary.max
    );
}

fn http_get(addr: SocketAddr, path: &str, extra_headers: &[(&str, String)]) -> (Duration, Vec<u8>) {
    let mut stream = connect(addr);
    let mut request = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n");
    for (name, value) in extra_headers {
        request.push_str(name);
        request.push_str(": ");
        request.push_str(value);
        request.push_str("\r\n");
    }
    request.push_str("\r\n");

    let started = Instant::now();
    stream
        .write_all(request.as_bytes())
        .expect("write HTTP request");
    let response = read_http_response(&mut stream).expect("read HTTP response");
    (started.elapsed(), response)
}

fn read_http_response(reader: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut response = Vec::new();
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        let count = reader.read(&mut chunk)?;
        if count == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "connection closed before HTTP headers completed",
            ));
        }
        response.extend_from_slice(&chunk[..count]);
        if let Some(offset) = response.windows(4).position(|window| window == b"\r\n\r\n") {
            break offset + 4;
        }
    };

    let headers = std::str::from_utf8(&response[..header_end]).map_err(|_| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "HTTP headers are not valid UTF-8",
        )
    })?;
    let content_length = headers
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("Content-Length")
                .then(|| value.trim().parse::<usize>().ok())
                .flatten()
        })
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing Content-Length"))?;
    let response_length = header_end
        .checked_add(content_length)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "HTTP response is too large"))?;

    while response.len() < response_length {
        let remaining = response_length - response.len();
        let read_length = remaining.min(chunk.len());
        let count = reader.read(&mut chunk[..read_length])?;
        if count == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "connection closed before HTTP body completed",
            ));
        }
        response.extend_from_slice(&chunk[..count]);
    }
    response.truncate(response_length);
    Ok(response)
}

fn response_body(response: &[u8]) -> &[u8] {
    let boundary = response
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .expect("HTTP response has no header terminator");
    &response[boundary + 4..]
}

#[test]
fn serial_request_uses_big_endian_frame_format() {
    assert_eq!(
        serial_request(0x0102_0304, b"abc"),
        b"HSP1\x01\x02\x03\x04\x00\x03abc"
    );
}

#[test]
fn percentile_uses_nearest_rank() {
    let samples: Vec<_> = (1..=100).map(Duration::from_micros).collect();
    assert_eq!(percentile(&samples, 50), Duration::from_micros(50));
    assert_eq!(percentile(&samples, 95), Duration::from_micros(95));
    assert_eq!(percentile(&samples, 99), Duration::from_micros(99));
}

#[test]
fn response_body_starts_after_http_headers() {
    assert_eq!(
        response_body(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nOK"),
        b"OK"
    );
}

struct ResponseWithoutEof {
    bytes: &'static [u8],
    offset: usize,
}

impl Read for ResponseWithoutEof {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.offset == self.bytes.len() {
            return Err(std::io::Error::from(std::io::ErrorKind::WouldBlock));
        }
        let count = buf.len().min(self.bytes.len() - self.offset);
        buf[..count].copy_from_slice(&self.bytes[self.offset..self.offset + count]);
        self.offset += count;
        Ok(count)
    }
}

#[test]
fn http_response_finishes_after_content_length_without_waiting_for_eof() {
    let bytes = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nOK";
    let mut reader = ResponseWithoutEof { bytes, offset: 0 };

    assert_eq!(read_http_response(&mut reader).unwrap(), bytes);
}

#[test]
#[ignore = "requires performance-test firmware and UART echo wiring"]
fn serial_console_latency() {
    let addr = socket_addr("BMC_HOST", "169.254.1.2", PERFORMANCE_PORT);
    let samples = env_usize("PERF_SAMPLES", 100);
    let payload_len = env_usize("PERF_SERIAL_BYTES", 32).min(MAX_PAYLOAD_LEN);
    let payload = vec![0x5a; payload_len];
    let mut stream = connect(addr);
    let mut total_samples = Vec::with_capacity(samples);
    let mut uart_samples = Vec::with_capacity(samples);
    let mut telnet_bmc_samples = Vec::with_capacity(samples);

    for sequence in 0..samples as u32 {
        let request = serial_request(sequence, &payload);
        let started = Instant::now();
        stream
            .write_all(&request)
            .expect("write serial measurement request");
        let response = read_serial_response(&mut stream);
        let total = started.elapsed();

        assert_eq!(response.sequence, sequence);
        assert_eq!(response.payload, payload);
        assert!(
            response.uart_rtt <= total,
            "BMC UART RTT exceeds host total RTT"
        );
        total_samples.push(total);
        uart_samples.push(response.uart_rtt);
        telnet_bmc_samples.push(total - response.uart_rtt);
    }

    print_summary("serial total RTT", &total_samples);
    print_summary("UART path RTT", &uart_samples);
    print_summary("Telnet/BMC overhead estimate", &telnet_bmc_samples);
}

#[test]
#[ignore = "requires STM32 BMC on the lab network"]
fn redfish_http_latency() {
    let addr = socket_addr("BMC_HOST", "169.254.1.2", 80);
    let samples = env_usize("PERF_SAMPLES", 100);

    for path in ["/ping", "/redfish/v1", "/redfish/v1/Systems/1"] {
        let mut timings = Vec::with_capacity(samples);
        for _ in 0..samples {
            let (elapsed, response) = http_get(addr, path, &[]);
            assert!(
                response.starts_with(b"HTTP/1.1 200 "),
                "non-200 response for {path}"
            );
            timings.push(elapsed);
        }
        print_summary(&format!("Redfish GET {path}"), &timings);
    }
}

#[test]
#[ignore = "requires the remote image server on the lab network"]
fn image_server_pull_throughput() {
    let addr = socket_addr("IMAGE_HOST", "169.254.1.1", 8000);
    let bytes = env_usize("PERF_IMAGE_BYTES", 1024 * 1024);
    let samples = env_usize("PERF_IMAGE_SAMPLES", 10);
    let range = format!("bytes=0-{}", bytes - 1);
    let mut timings = Vec::with_capacity(samples);

    for _ in 0..samples {
        let (elapsed, response) = http_get(addr, "/image", &[("Range", range.clone())]);
        assert!(
            response.starts_with(b"HTTP/1.1 206 "),
            "image server did not return 206"
        );
        assert_eq!(
            response_body(&response).len(),
            bytes,
            "short image response"
        );
        timings.push(elapsed);
    }

    print_summary("image server Range pull", &timings);
    let median = summarize(&timings).median.as_secs_f64();
    println!(
        "median throughput: {:.2} MiB/s",
        bytes as f64 / median / 1024.0 / 1024.0
    );
}
