import argparse
import unittest
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import uart_console as console


class HttpHelpersTest(unittest.TestCase):
    def test_body_extracts_response_body_after_header_separator(self):
        resp = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nOK"
        self.assertEqual(console._body(resp), "OK")

    def test_body_returns_stripped_input_when_no_headers_exist(self):
        self.assertEqual(console._body("  raw body  "), "raw body")

    def test_format_size_uses_binary_units(self):
        self.assertEqual(console._format_size(512), "512 B")
        self.assertEqual(console._format_size(1536), "1.5 KiB")
        self.assertEqual(console._format_size(2 * 1024 * 1024), "2.0 MiB")

    def test_build_http_request_uses_compact_content_length(self):
        req = console._build_http_request(
            "POST",
            "/redfish/v1/Systems/1/Actions/ComputerSystem.Reset",
            "169.254.1.2",
            b'{"ResetType":"On"}',
        )

        self.assertIn(b"POST /redfish/v1/Systems/1/Actions/ComputerSystem.Reset HTTP/1.1\r\n", req)
        self.assertIn(b"Host: 169.254.1.2\r\n", req)
        self.assertIn(b"Content-Length: 18\r\n", req)
        self.assertTrue(req.endswith(b'\r\n\r\n{"ResetType":"On"}'))


class TelnetFilteringTest(unittest.TestCase):
    def test_strip_telnet_negotiation_removes_do_will_sequences(self):
        raw = b"boot" + bytes([255, 253, 3, 255, 251, 1]) + b"log"
        self.assertEqual(console.strip_telnet_negotiation(raw), b"bootlog")

    def test_strip_telnet_negotiation_preserves_escaped_iac_byte(self):
        raw = b"a" + bytes([255, 255]) + b"b"
        self.assertEqual(console.strip_telnet_negotiation(raw), b"a" + bytes([255]) + b"b")

    def test_strip_telnet_negotiation_removes_subnegotiation_and_dsr(self):
        raw = b"a" + bytes([255, 250, 1, 2, 255, 240]) + b"\x1b[6n" + b"b"
        self.assertEqual(console.strip_telnet_negotiation(raw), b"ab")


class ConfigTest(unittest.TestCase):
    def test_apply_config_updates_all_connection_defaults(self):
        old_values = (
            console.HOST,
            console.PORT,
            console.HTTP_PORT,
            console.IMG_SERVER_HOST,
            console.IMG_SERVER_PORT,
        )
        try:
            args = argparse.Namespace(
                stm32_host="10.0.0.2",
                uart_port=1234,
                http_port=8080,
                img_host="10.0.0.1",
                img_port=9000,
            )

            console.apply_config(args)

            self.assertEqual(console.HOST, "10.0.0.2")
            self.assertEqual(console.PORT, 1234)
            self.assertEqual(console.HTTP_PORT, 8080)
            self.assertEqual(console.IMG_SERVER_HOST, "10.0.0.1")
            self.assertEqual(console.IMG_SERVER_PORT, 9000)
        finally:
            (
                console.HOST,
                console.PORT,
                console.HTTP_PORT,
                console.IMG_SERVER_HOST,
                console.IMG_SERVER_PORT,
            ) = old_values


if __name__ == "__main__":
    unittest.main()
