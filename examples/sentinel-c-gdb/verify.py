import json
import subprocess
import sys

def run_binary(path: str) -> dict:
    proc = subprocess.run([path], capture_output=True, text=True, check=True)
    return {"stdout": proc.stdout.strip(), "returncode": proc.returncode}

if __name__ == "__main__":
    target = sys.argv[1] if len(sys.argv) > 1 else "./sentinel_bin"
    print(json.dumps(run_binary(target), ensure_ascii=False))
