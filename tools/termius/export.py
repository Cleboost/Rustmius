#!/usr/bin/env python3
"""Write Termius' local data to one JSON file that Rustmius can import. See README.md."""

import argparse
import json
import os
import sys

FORMAT = "rustmius-termius"


def build_payload(model, snippet_rows):
    """Convert a termius-export model, plus decrypted snippet rows, to the import format."""
    key_ids = {id(key): index for index, key in enumerate(model.keys)}
    host_ids = {id(host): index for index, host in enumerate(model.hosts)}
    return {
        "format": FORMAT,
        "version": 1,
        "keys": [
            {"label": k.label, "private_key": k.private_key, "passphrase": k.passphrase}
            for k in model.keys
        ],
        "hosts": [
            {
                "label": h.label,
                "group": h.group,
                "address": h.address,
                "port": h.port,
                "username": h.username,
                "password": h.password,
                "key": key_ids.get(id(h.key)),
            }
            for h in model.hosts
        ],
        "forwards": [
            {
                "label": f.label,
                "host": host_ids[id(h)],
                "kind": f.type,
                "bind_host": f.bound_address,
                "bind_port": f.local_port,
                "target_host": f.target_host,
                "target_port": f.target_port,
            }
            for h in model.hosts
            for f in h.forwards
        ],
        "snippets": [
            {"label": str(row.get("label") or ""), "command": row["script"]}
            for row in snippet_rows
            if isinstance(row.get("script"), str) and row["script"].strip()
        ],
        "known_hosts": [k.to_line() for k in model.known_hosts],
    }


def write_private(path, text):
    """Create the file readable only by its owner, refusing to overwrite or follow links."""
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, "w", encoding="utf-8") as out:
        out.write(text)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", help="file to create; it will contain secrets in plain text")
    parser.add_argument("--data-dir", help="Termius data folder, if it is not found by itself")
    parser.add_argument("--local-key-file", help="file with the base64 localKey")
    args = parser.parse_args()

    from termius_export import source
    from termius_export.crypto import DecryptionFailed, Decryptor, first_ciphertext
    from termius_export.datadir import default_data_dir
    from termius_export.localkey import LocalKeyNotFound, load_local_key
    from termius_export.normalize import build_model

    source.WANTED_DATABASES = (*source.WANTED_DATABASES, "snippets")
    data_dir = args.data_dir or default_data_dir()
    if not data_dir:
        sys.exit("Termius' data folder was not found. Pass it with --data-dir.")
    try:
        tables = source.read_tables(source.locate_leveldb(data_dir))
    except source.IndexedDbNotFound as error:
        sys.exit(str(error))
    sample = first_ciphertext(tables.tables)

    def fits(key):
        try:
            Decryptor.from_base64(key).field(sample)
        except (DecryptionFailed, ValueError):
            return False
        return True

    try:
        key, _ = load_local_key(args.local_key_file, fits if sample else None)
    except LocalKeyNotFound as error:
        sys.exit(str(error))
    if sample and not fits(key):
        sys.exit("That localKey does not decrypt this Termius data.")
    decryptor = Decryptor.from_base64(key)
    model = build_model(tables, decryptor)
    payload = build_payload(model, [decryptor.walk(r) for r in tables.get("snippets")])

    write_private(args.output, json.dumps(payload, ensure_ascii=False, indent=2))
    for name in ("hosts", "keys", "forwards", "snippets", "known_hosts"):
        print(f"{name}: {len(payload[name])}")
    proxied = sum(1 for h in model.hosts if h.proxy)
    if proxied:
        print(f"Warning: {proxied} hosts use an HTTP/SOCKS proxy, which is not exported.")
    print(f"\n{args.output} contains passwords and private keys. Delete it after importing.")


if __name__ == "__main__":
    main()
