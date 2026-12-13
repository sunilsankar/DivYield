"""Compares the Rust API against the Python API, endpoint by endpoint.

Usage:
    cargo build            # in rust/
    backend/.venv/bin/python rust/parity/check_parity.py

Both servers run against a throwaway copy of data/divyield.db, so write
endpoints can be compared without touching the real database.
"""
from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from typing import Any

import httpx

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
# Use the interpreter that runs this script so it works in CI and locally.
PYTHON = sys.executable
RUST_BIN = os.path.join(ROOT, "rust", "target", "debug", "divyield")
PY_PORT = 8124
RUST_PORT = 8125

# Fields that legitimately differ between two runs.
VOLATILE = {"timestamp"}

# (method, path, json body) - responses are compared field by field.
CASES = [
    ("GET", "/api/v1/health", None),
    ("GET", "/api/v1/updates", None),
    ("GET", "/api/v1/portfolio", None),
    ("GET", "/api/v1/holdings", None),
    ("GET", "/api/v1/transactions", None),
    ("GET", "/api/v1/transactions?limit=10&offset=5", None),
    ("GET", "/api/v1/transactions?ticker=AAPL", None),
    ("GET", "/api/v1/transactions?type=buy", None),
    ("GET", "/api/v1/dividends", None),
    ("GET", "/api/v1/dividends/expected", None),
    ("GET", "/api/v1/calendar", None),
    ("GET", "/api/v1/calendar?year=2026", None),
    ("GET", "/api/v1/calendar?month=3", None),
    ("GET", "/api/v1/calendar?status=received&ticker=AAPL", None),
    ("GET", "/api/v1/calendar?from_date=2024-01-01&to_date=2024-12-31", None),
    ("GET", "/api/v1/preferences", None),
    ("GET", "/api/v1/mappings", None),
    ("GET", "/api/v1/data-tools/cash-interest", None),
    ("GET", "/api/v1/data-tools/cash-interest?limit=5", None),
    ("GET", "/api/v1/export/transactions", None),
    ("GET", "/api/v1/export/dividends", None),
    ("GET", "/api/v1/export/yahoo", None),
    ("GET", "/api/v1/data-tools/export.csv?dataset=holdings", None),
    ("GET", "/api/v1/data-tools/export.csv?dataset=transactions", None),
    ("GET", "/api/v1/data-tools/export.csv?dataset=dividends", None),
    ("GET", "/api/v1/tax/rules", None),
    ("GET", "/api/v1/tax/netherlands", None),
    ("GET", "/api/v1/tax/netherlands?year=2024&has_fiscal_partner=true", None),
    ("GET", "/api/v1/tax/netherlands?investments_override=100000&cash_override=5000", None),
    ("GET", "/api/v1/tax/netherlands/export", None),
    ("GET", "/api/v1/tax/netherlands/export?year=2026&has_fiscal_partner=true", None),
    ("GET", "/api/v1/tax/summary", None),
    ("GET", "/api/v1/tax/report", None),
    ("GET", "/api/v1/security/status", None),
    ("GET", "/api/v1/connections", None),
    ("GET", "/api/v1/sync/status", None),
    ("GET", "/api/v1/sync/settings", None),
    ("GET", "/api/v1/analytics/overview", None),
    ("GET", "/api/v1/analytics/allocation", None),
    ("GET", "/api/v1/analytics/dividends", None),
    ("GET", "/api/v1/analytics/value", None),
    ("GET", "/api/v1/analytics/projections", None),
    (
        "GET",
        "/api/v1/analytics/projections?years=5&dividend_growth_rate=3.5"
        "&expected_price_growth=-1.5&annual_contribution=500&dividend_reinvestment=false",
        None,
    ),
    ("GET", "/api/v1/analytics/growth", None),
    ("GET", "/api/v1/analytics/diversification", None),
    ("GET", "/api/v1/analytics/income-planner", None),
    # write endpoints (both servers write to the same throwaway database)
    ("POST", "/api/v1/preferences", {"base_currency": "USD"}),
    ("POST", "/api/v1/mappings", {"trading212_ticker": "PARITY", "yahoo_ticker": "PARITY_Y"}),
    (
        "POST",
        "/api/v1/data-tools/cash-interest/estimate",
        {
            "average_balance": 1000.0,
            "annual_rate_percent": 2.5,
            "period_start": "2026-01-01",
            "period_end": "2026-01-31",
        },
    ),
    (
        "POST",
        "/api/v1/data-tools/manual-holdings",
        {
            "ticker": "PARITY",
            "quantity": 2.0,
            "average_price": 10.0,
            "external_id": "PARITY_HOLDING_1",
        },
    ),
    (
        "POST",
        "/api/v1/data-tools/manual-transactions",
        {
            "type": "BUY",
            "amount": 20.0,
            "ticker": "PARITY",
            "date": "2026-01-02",
            "external_id": "PARITY_TX_1",
        },
    ),
    (
        "POST_CSV",
        "/api/v1/data-tools/import.csv?dataset=holdings",
        "ticker,name,quantity,average_price,current_price,market_value,currency,sector,"
        "annual_dividend,dividend_yield,payout_frequency\r\n"
        "PARITY2,Parity Two,2,10,12,24,EUR,Tech,1,0.5,Annual\r\n",
    ),
    ("POST", "/api/v1/sync/settings", {"sync_frequency": "daily"}),
    # The copied credentials are stripped, so both backends answer without
    # touching the live Trading 212 account.
    ("POST", "/api/v1/credentials/trading212/test", {}),
    ("POST", "/api/v1/sync", {}),
    ("POST", "/api/v1/security/verify", {"password": "parity"}),
    (
        "POST",
        "/api/v1/credentials/trading212",
        {"api_key": "PARITYKEY0000", "api_secret": "paritysecret", "environment": "demo"},
    ),
    ("POST", "/api/v1/security/set", {"password": "parity", "current_password": "parity"}),
    ("GET", "/api/v1/security/status", None),
    ("POST", "/api/v1/security/remove", {"current_password": "parity"}),
]

# Endpoints that must fail with the exact same status and body.
INVALID_ENDPOINTS = [
    ("GET", "/api/v1/transactions?limit=0", None),
    ("GET", "/api/v1/transactions?limit=abc", None),
    ("GET", "/api/v1/transactions?limit=201", None),
    ("GET", "/api/v1/transactions?offset=-1", None),
    ("GET", "/api/v1/calendar?month=13", None),
    ("GET", "/api/v1/nope", None),
    ("GET", "/api/v1/data-tools/export.csv?dataset=bogus", None),
    ("POST", "/api/v1/preferences", {"base_currency": "XYZ"}),
    ("POST", "/api/v1/data-tools/manual-holdings", {"ticker": "X", "quantity": 0, "average_price": 1}),
    ("POST", "/api/v1/data-tools/manual-transactions", {"type": "NOPE", "amount": 1}),
    ("POST_CSV", "/api/v1/data-tools/import.csv?dataset=holdings", "ticker,name\r\nX,Y\r\n"),
    ("GET", "/api/v1/tax/netherlands?year=2023", None),
    ("GET", "/api/v1/tax/netherlands?year=abc", None),
    ("GET", "/api/v1/tax/netherlands?has_fiscal_partner=maybe", None),
    ("GET", "/api/v1/tax/netherlands?investments_override=-5", None),
    ("POST", "/api/v1/sync/settings", {"sync_frequency": "weekly"}),
    ("POST", "/api/v1/security/verify", {}),
    ("POST", "/api/v1/security/verify", {"password": ""}),
    ("POST", "/api/v1/credentials/trading212", {"api_key": ""}),
    ("POST", "/api/v1/credentials/trading212", {"api_key": "x", "environment": "sandbox"}),
    ("GET", "/api/v1/analytics/projections?years=0", None),
    ("GET", "/api/v1/analytics/projections?years=31", None),
    ("GET", "/api/v1/analytics/projections?years=abc", None),
    ("GET", "/api/v1/analytics/projections?dividend_growth_rate=51", None),
    ("GET", "/api/v1/analytics/projections?expected_price_growth=-25", None),
    ("GET", "/api/v1/analytics/projections?annual_contribution=-1", None),
    ("GET", "/api/v1/analytics/projections?dividend_reinvestment=maybe", None),
]


def wait_for(url: str, process: subprocess.Popen, timeout: float = 30.0) -> None:
    deadline = time.time() + timeout
    while time.time() < deadline:
        if process.poll() is not None:
            raise RuntimeError(f"server exited early: {url}")
        try:
            httpx.get(url, timeout=2.0)
            return
        except httpx.HTTPError:
            time.sleep(0.2)
    raise RuntimeError(f"server did not start: {url}")


def strip_trading212_credentials(data_dir: str) -> None:
    """Removes the Trading 212 credentials from the copied secret store.

    The parity run must never reach the live account, so the copied store is
    rewritten without the Trading 212 keys.
    """
    key_path = os.path.join(data_dir, ".secret.key")
    store_path = os.path.join(data_dir, ".secrets.enc")
    if not (os.path.exists(key_path) and os.path.exists(store_path)):
        return
    from cryptography.fernet import Fernet

    with open(key_path, "rb") as handle:
        key = handle.read().strip()
    with open(store_path, "rb") as handle:
        token = handle.read()
    try:
        store = json.loads(Fernet(key).decrypt(token))
    except Exception:
        return
    for name in ("trading212_api_key", "trading212_api_secret", "trading212_environment"):
        store.pop(name, None)
    with open(store_path, "wb") as handle:
        handle.write(Fernet(key).encrypt(json.dumps(store).encode()))


def diff(python: Any, rust: Any, path: str = "") -> list[str]:
    """Returns a list of human readable differences between two JSON values."""
    if isinstance(python, dict) and isinstance(rust, dict):
        problems = []
        for key in sorted(set(python) | set(rust)):
            if key in VOLATILE:
                continue
            if key not in python:
                problems.append(f"{path}.{key}: only in rust ({rust[key]!r})")
            elif key not in rust:
                problems.append(f"{path}.{key}: only in python ({python[key]!r})")
            else:
                problems += diff(python[key], rust[key], f"{path}.{key}")
        return problems
    if isinstance(python, list) and isinstance(rust, list):
        if len(python) != len(rust):
            return [f"{path}: length {len(python)} (python) vs {len(rust)} (rust)"]
        problems = []
        for index, (left, right) in enumerate(zip(python, rust)):
            problems += diff(left, right, f"{path}[{index}]")
        return problems
    if type(python) is not type(rust) and not (
        isinstance(python, (int, float))
        and isinstance(rust, (int, float))
        and not isinstance(python, bool)
    ):
        return [f"{path}: type {type(python).__name__} vs {type(rust).__name__}"]
    if python != rust:
        return [f"{path}: {python!r} (python) vs {rust!r} (rust)"]
    return []


def call(client: httpx.Client, port: int, method: str, path: str, body: Any) -> httpx.Response:
    url = f"http://127.0.0.1:{port}{path}"
    if method == "GET":
        return client.get(url)
    if method == "POST_CSV":
        return client.post(
            url,
            content=body,
            headers={"Content-Type": "text/csv"},
        )
    return client.request(method, url, json=body)


def main() -> int:
    if not os.path.exists(RUST_BIN):
        print(f"missing {RUST_BIN}; run `cargo build` in rust/ first", file=sys.stderr)
        return 2

    data_dir = tempfile.mkdtemp(prefix="divyield-parity-")
    source_db = os.path.join(ROOT, "data", "divyield.db")
    if os.path.exists(source_db):
        shutil.copy(source_db, os.path.join(data_dir, "divyield.db"))
    for name in (".secret.key", ".secrets.enc"):
        source = os.path.join(ROOT, "data", name)
        if os.path.exists(source):
            shutil.copy(source, os.path.join(data_dir, name))
    strip_trading212_credentials(data_dir)

    env = {**os.environ, "DIVYIELD_DATA_DIR": data_dir, "DIVYIELD_NO_KEYRING": "1"}
    # The null keyring backend makes Python use the same encrypted file as Rust.
    python_env = {
        **env,
        "PYTHONPATH": os.path.join(ROOT, "backend"),
        "PYTHON_KEYRING_BACKEND": "keyring.backends.null.Keyring",
    }
    python_server = subprocess.Popen(
        [PYTHON, "-m", "uvicorn", "app.main:app", "--port", str(PY_PORT), "--log-level", "warning"],
        cwd=os.path.join(ROOT, "backend"),
        env=python_env,
    )
    rust_server = subprocess.Popen(
        [RUST_BIN, "--server-only", "--port", str(RUST_PORT)],
        cwd=ROOT,
        env=env,
    )

    try:
        wait_for(f"http://127.0.0.1:{PY_PORT}/api/v1/health", python_server)
        wait_for(f"http://127.0.0.1:{RUST_PORT}/api/v1/health", rust_server)

        failures = 0
        with httpx.Client(timeout=30.0) as client:
            for method, path, body in CASES:
                left = call(client, PY_PORT, method, path, body)
                right = call(client, RUST_PORT, method, path, body)
                label = f"{method} {path}"

                if left.status_code != right.status_code:
                    failures += 1
                    print(f"FAIL {label}: status {left.status_code} vs {right.status_code}")
                    print(f"  python: {left.text[:400]}")
                    print(f"  rust:   {right.text[:400]}")
                    continue

                if "text/csv" in left.headers.get("content-type", ""):
                    if left.text != right.text:
                        failures += 1
                        print(f"FAIL {label}: csv differs")
                        for number, (a, b) in enumerate(
                            zip(left.text.splitlines(), right.text.splitlines())
                        ):
                            if a != b:
                                print(f"  line {number + 1}:")
                                print(f"    python: {a!r}")
                                print(f"    rust:   {b!r}")
                                break
                    else:
                        print(f"ok   {label}")
                    continue

                try:
                    left_body = left.json()
                    right_body = right.json()
                except json.JSONDecodeError:
                    failures += 1
                    print(f"FAIL {label}: not JSON ({left.status_code})")
                    continue

                problems = diff(left_body, right_body)
                if problems:
                    failures += 1
                    print(f"FAIL {label}")
                    for problem in problems[:20]:
                        print(f"  {problem}")
                    if len(problems) > 20:
                        print(f"  ... {len(problems) - 20} more")
                else:
                    print(f"ok   {label}")

            for method, path, body in INVALID_ENDPOINTS:
                left = call(client, PY_PORT, method, path, body)
                right = call(client, RUST_PORT, method, path, body)
                label = f"{method} {path}"
                if left.status_code != right.status_code or left.text != right.text:
                    failures += 1
                    print(f"FAIL {label}")
                    print(f"  python: {left.status_code} {left.text[:400]}")
                    print(f"  rust:   {right.status_code} {right.text[:400]}")
                else:
                    print(f"ok   {label}")

        if failures:
            print(f"\n{failures} endpoint(s) differ")
            return 1
        print("\nall endpoints match")
        return 0
    finally:
        python_server.terminate()
        rust_server.terminate()
        python_server.wait(timeout=10)
        rust_server.wait(timeout=10)
        shutil.rmtree(data_dir, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
