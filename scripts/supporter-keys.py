#!/usr/bin/env python3
"""Gift keys for the supporter pack, numbers 1 to 20 (checked by website/functions/api/key.js). Buyers get theirs from the shop.

  supporter-keys.py <private key file> <first number> <last number>   prints one key per line
  supporter-keys.py <private key file>                                makes the file if there is none, prints the public key

Whoever has the private key file can make keys: it never goes into the repository. If it is lost, make a new
one and put its public key into key.js.
"""
import base64, os, sys
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey

path = sys.argv[1]
if not os.path.exists(path):
    with os.fdopen(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "w") as f:
        f.write(Ed25519PrivateKey.generate().private_bytes_raw().hex())
key = Ed25519PrivateKey.from_private_bytes(bytes.fromhex(open(path).read().strip()))
if len(sys.argv) < 4:
    sys.exit(print(key.public_key().public_bytes_raw().hex()))
for n in range(int(sys.argv[2]), int(sys.argv[3]) + 1):
    body = n.to_bytes(4, "big")
    print("XENON-" + base64.b32encode(body + key.sign(b"xenon supporter " + body)).decode().rstrip("="))
