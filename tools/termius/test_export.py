"""Run with: python3 -m unittest discover tools/termius"""

import os
import stat
import tempfile
import unittest
from types import SimpleNamespace as NS

from export import build_payload, write_private


class ExportTest(unittest.TestCase):
    def test_links_keys_and_forwards_by_position(self):
        unused = NS(label="k0", private_key="A", passphrase="")
        used = NS(label="k1", private_key="B", passphrase="p")
        forward = NS(label="f", type="Local", bound_address="127.0.0.1", local_port=1,
                     target_host="db", target_port=2)
        host = dict(label="", group="Prod", port=22, username="u", password="")
        hosts = [NS(address="a", key=None, forwards=[], **host),
                 NS(address="b", key=used, forwards=[forward], **host)]
        model = NS(keys=[unused, used], hosts=hosts,
                   known_hosts=[NS(to_line=lambda: "b ssh-ed25519 AAAA")])
        rows = [{"label": None, "script": "ls"}, {"label": "x", "script": " "}, {"label": "y"}]

        payload = build_payload(model, rows)
        self.assertEqual([h["key"] for h in payload["hosts"]], [None, 1])
        self.assertEqual(payload["hosts"][0]["group"], "Prod")
        self.assertEqual(payload["forwards"][0]["host"], 1)
        self.assertEqual(payload["snippets"], [{"label": "", "command": "ls"}])
        self.assertEqual(payload["known_hosts"], ["b ssh-ed25519 AAAA"])

    def test_output_is_private_and_never_overwrites(self):
        with tempfile.TemporaryDirectory() as folder:
            path = os.path.join(folder, "out.json")
            write_private(path, "secret")
            if os.name == "posix":
                self.assertEqual(stat.S_IMODE(os.stat(path).st_mode), 0o600)
            with self.assertRaises(FileExistsError):
                write_private(path, "other")


if __name__ == "__main__":
    unittest.main()
