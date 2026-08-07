import unittest
from pathlib import Path
import sys
import types

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

if "aiohttp" not in sys.modules:
    aiohttp = types.ModuleType("aiohttp")
    aiohttp.web = types.SimpleNamespace()
    sys.modules["aiohttp"] = aiohttp
    sys.modules["aiohttp.web"] = aiohttp.web

import remote_image_server as server


class HttpRangeToSliceTest(unittest.TestCase):
    def test_exact_range_is_inclusive(self):
        self.assertEqual(server.http_range_to_slice("bytes=0-511", 1024), (0, 511))
        self.assertEqual(server.http_range_to_slice("bytes=512-1023", 1024), (512, 1023))

    def test_open_ended_range_extends_to_last_byte(self):
        self.assertEqual(server.http_range_to_slice("bytes=512-", 1024), (512, 1023))

    def test_suffix_range_reads_from_tail(self):
        self.assertEqual(server.http_range_to_slice("bytes=-128", 1024), (896, 1023))
        self.assertEqual(server.http_range_to_slice("bytes=-1", 1024), (1023, 1023))
        self.assertEqual(server.http_range_to_slice("bytes=-2048", 1024), (0, 1023))

    def test_bad_or_out_of_bounds_ranges_are_rejected(self):
        bad_ranges = [
            None,
            "",
            "items=0-1",
            "bytes=abc-9",
            "bytes=9-8",
            "bytes=-abc",
            "bytes=0-1024",
            "bytes=-0",
        ]

        for range_header in bad_ranges:
            with self.subTest(range_header=range_header):
                self.assertIsNone(server.http_range_to_slice(range_header, 1024))


class ImageSelectionTest(unittest.TestCase):
    def test_resolve_initial_image_accepts_absolute_path_and_name(self):
        images = [
            Path("/tmp/a.img").resolve(),
            Path("/tmp/b.raw").resolve(),
        ]

        self.assertEqual(server.resolve_initial_image(str(images[0]), images), images[0])
        self.assertEqual(server.resolve_initial_image("b.raw", images), images[1])


if __name__ == "__main__":
    unittest.main()
