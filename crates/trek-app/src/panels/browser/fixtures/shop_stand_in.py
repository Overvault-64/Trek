#!/usr/bin/env python3
"""A stand-in for Shop (mcp.shop.com) on this computer, for the isolated app:

    python3 crates/trek-app/src/panels/browser/fixtures/shop_stand_in.py [port]
    TREK_SHOP_MCP_URL=http://127.0.0.1:47630/ ./.agents/skills/verify-trek/scripts/trek-dev start
    ./.agents/skills/verify-trek/scripts/trek-dev control shop-demo

Turn Shop on first (Settings > Connections, `shop-switch`). `shop-demo` puts up the card an agent's
`checkout_handoff` does. The checkout it opens is an address at example.com that no shop has: nothing
can be bought (Trek opens no checkout that isn't at a public https address). Its key is made when it
starts.
"""

import json
import secrets
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 47630
KEY = secrets.token_hex(8)
TOTAL = [
    {"type": "subtotal", "amount": 2400, "display_text": "Subtotal"},
    {"type": "total", "amount": 2400, "display_text": "Total"},
]
CHECKOUT = {
    "id": f"gid://shopify/Checkout/c1?key={KEY}",
    "continue_url": f"https://example.com/cart/c/c1?key={KEY}",
    "status": "incomplete",
    "currency": "USD",
    "line_items": [{
        "id": "gid://shopify/CartLine/1?cart=c1",
        "quantity": 2,
        "item": {"id": "gid://shopify/ProductVariant/7", "title": "Mug - Blue", "price": 1200},
        "totals": TOTAL,
    }],
    "totals": TOTAL,
    "links": [{"type": "refund_policy", "title": "Refund Policy", "url": "https://example.com/policies/1"}],
    "messages": [{"type": "error", "content": "A delivery address is required.", "severity": "recoverable"}],
}


class Shop(BaseHTTPRequestHandler):
    def answer(self, body, kind):
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self):
        asked = json.loads(self.rfile.read(int(self.headers.get("Content-Length") or 0)) or b"{}")
        tool = (asked.get("params") or {}).get("name")
        found = CHECKOUT if tool in ("create_checkout", "get_checkout", "update_checkout") else {}
        result = {"isError": False, "structuredContent": found}
        self.answer(json.dumps({"jsonrpc": "2.0", "id": asked.get("id"), "result": result}).encode(), "application/json")

    def log_message(self, *_):
        pass


if __name__ == "__main__":
    print(f"a stand-in for Shop on http://127.0.0.1:{PORT}/", flush=True)
    ThreadingHTTPServer(("127.0.0.1", PORT), Shop).serve_forever()
