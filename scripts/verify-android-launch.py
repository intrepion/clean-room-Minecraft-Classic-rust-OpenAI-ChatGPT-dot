"""Verify the launcher view after the JNI world and save checks finish."""
import sys
from xml.etree import ElementTree

PACKAGE = "com.intrepion.ochrereach"
READY = "Ochre Reach: engine ready"


def engine_ready(root):
    return any(
        node.get("package") == PACKAGE and node.get("text") == READY
        for node in root.iter("node")
    )


if __name__ == "__main__":
    if len(sys.argv) != 2 or not engine_ready(ElementTree.parse(sys.argv[1]).getroot()):
        sys.exit("Did not find Ochre Reach's engine-ready view")
    print("Android showed the engine-ready view after the Rust snapshot round trip.")
