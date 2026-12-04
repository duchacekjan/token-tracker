#!/usr/bin/env python3
"""Save the quota fields emitted by the Antigravity CLI status line."""

import json
import math
import os
import sys
import tempfile
from datetime import datetime, timezone
from pathlib import Path


OUTPUT_PATH = Path.home() / ".gemini/antigravity-cli/token-tracker-quota.json"


def number(value):
    return isinstance(value, (int, float)) and not isinstance(value, bool) and math.isfinite(value)


def save_snapshot(payload, output_path=OUTPUT_PATH):
    """Write a sanitized snapshot and leave the last good one on invalid input."""
    if not isinstance(payload, dict) or not isinstance(payload.get("quota"), dict):
        return False

    quota = {}
    for bucket_id, bucket in payload["quota"].items():
        if not isinstance(bucket_id, str) or not bucket_id or not isinstance(bucket, dict):
            continue
        fraction = bucket.get("remaining_fraction")
        amount = bucket.get("remaining_amount")
        entry = {}
        if number(fraction) and 0 <= fraction <= 1:
            entry["remaining_fraction"] = fraction
        if number(amount) and amount >= 0:
            entry["remaining_amount"] = amount
        if not entry:
            continue
        if isinstance(bucket.get("reset_time"), str):
            entry["reset_time"] = bucket["reset_time"]
        seconds = bucket.get("reset_in_seconds")
        if number(seconds) and seconds >= 0:
            entry["reset_in_seconds"] = seconds
        if isinstance(bucket.get("disabled"), bool):
            entry["disabled"] = bucket["disabled"]
        quota[bucket_id] = entry

    if not quota:
        return False

    snapshot = {
        "observedAt": datetime.now(timezone.utc).isoformat().replace("+00:00", "Z"),
        "quota": quota,
    }
    output_path = Path(output_path)
    output_path.parent.mkdir(parents=True, exist_ok=True)
    temporary_path = None
    try:
        with tempfile.NamedTemporaryFile(
            mode="w", encoding="utf-8", dir=output_path.parent, prefix=".quota-", delete=False
        ) as temporary:
            temporary_path = Path(temporary.name)
            os.fchmod(temporary.fileno(), 0o600)
            json.dump(snapshot, temporary, allow_nan=False, separators=(",", ":"))
            temporary.write("\n")
        os.replace(temporary_path, output_path)
    finally:
        if temporary_path is not None:
            temporary_path.unlink(missing_ok=True)
    return True


def main():
    try:
        payload = json.load(sys.stdin)
        save_snapshot(payload)
    except (ValueError, OSError):
        # A bad status-line update must not interrupt the CLI or replace a snapshot.
        pass


if __name__ == "__main__":
    main()
