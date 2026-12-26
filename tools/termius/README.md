# Moving from Termius to Rustmius

Termius has no export for hosts and keys. This script reads its local database, decrypts it with
the key Termius keeps in your system keyring, and writes one file that Rustmius can import. Run it
on the computer where the Termius desktop app is installed and signed in. Nothing is uploaded.

```bash
python3 -m venv /tmp/termius-venv
/tmp/termius-venv/bin/pip install \
  "git+https://github.com/y01and3/termius-export@deeb98bbaa42726feedc5d271353f49a4886f97e"
/tmp/termius-venv/bin/python tools/termius/export.py ~/termius.json
```

On Linux, `secret-tool` (package `libsecret-tools` or `libsecret`) is also needed.

Then, in Rustmius: **New host ▾ → Import from Termius or CSV**, and enter `~/termius.json`.

> [!WARNING]
> `termius.json` contains your passwords and private keys **without encryption**. Delete it as soon
> as the import is done, and do not create it in a synced folder.

| Data | Imported |
| :--- | :--- |
| Hosts, including values inherited from groups | Yes |
| Passwords, private keys and passphrases | Yes |
| Port forwarding rules | Yes |
| Snippets | Yes |
| Known hosts | Yes, except hashed, wildcard, revoked and CA entries |
| HTTP / SOCKS proxies, host chains, tags, group folders | No. The script warns only about proxies |

The database reading and decryption are done by
[termius-export](https://github.com/y01and3/termius-export) (MIT), pinned to a fixed revision.
