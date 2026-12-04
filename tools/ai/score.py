"""D86: scores an AI model for TallyCheck's assistant with one command.

    python tools/ai/score.py <model folder> [--label name] [--keep]

<model folder> holds the model's two files: `model.gguf` (or any one .gguf) and `tokenizer.json`.

What it does, without touching any real books:
  1. makes a scratch data folder in the system's temp folder and links (or copies) the model into it;
  2. starts target/debug/accounting-server.exe on a free port (build it first:
     `cargo build -p api-server --bin accounting-server`);
  3. creates a made-up company through the API (3 customers, 4 invoices, 1 payment, 2 bills, 2 expenses);
  4. asks every question in tools/ai/score_questions.json through the real chat (/api/assistant/chat)
     and checks each answer: the lookup used, figures in its table, words that must or must not appear;
  5. writes tools/ai/results/<label>.md and .json, prints the score, and stops the server.

Run it for every new model and compare the scores before switching models.
"""
import argparse, json, os, re, secrets, shutil, socket, subprocess, sys, tempfile, time, urllib.error, urllib.request
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SERVER = ROOT / "target" / "debug" / ("accounting-server.exe" if os.name == "nt" else "accounting-server")
QUESTIONS = json.loads((ROOT / "tools" / "ai" / "score_questions.json").read_text(encoding="utf-8"))


class Api:
    def __init__(self, base):
        self.base, self.token = base, None

    def call(self, method, path, body=None, stream=False):
        req = urllib.request.Request(self.base + path, data=json.dumps(body).encode() if body is not None else None, method=method)
        req.add_header("Content-Type", "application/json")
        if self.token:
            req.add_header("Authorization", "Bearer " + self.token)
        try:
            r = urllib.request.urlopen(req, timeout=900)
        except urllib.error.HTTPError as e:
            raise SystemExit(f"{method} {path} -> {e.code} {e.read().decode()[:300]}")
        if stream:
            return r
        raw = r.read().decode()
        return json.loads(raw) if raw else None


def seed(api):
    password = "Score-" + secrets.token_urlsafe(12)  # throwaway; the folder is deleted afterwards
    api.token = api.call("POST", "/auth/first-run", {"username": "scoreadmin", "password": password})["accessToken"]
    api.call("PATCH", "/settings", {"company.name": "Lotus Test Traders"})
    accts = api.call("GET", "/accounts")
    code = lambda c: next(a["id"] for a in accts if a["code"] == c)
    cash, revenue, expense = code("1000"), code("4000"), code("6000")
    cust = {n: api.call("POST", "/customers", {"name": n, "phone": p})["id"]
            for n, p in [("Silva Stores", "0771234567"), ("Kamal Perera", "0712345678"), ("Blue Ocean Hotels", "0112345678")]}
    vend = {n: api.call("POST", "/vendors", {"name": n})["id"] for n in ["Lanka Hardware", "Dialog Telecom"]}
    invs = []
    for c, d, due, amt in [("Silva Stores", "2026-09-05", "2026-10-05", 120000), ("Kamal Perera", "2026-10-10", "2026-11-09", 45000),
                           ("Blue Ocean Hotels", "2026-11-02", "2026-12-02", 80000), ("Silva Stores", "2026-11-20", "2026-12-20", 30000)]:
        inv = api.call("POST", "/invoices", {"customerId": cust[c], "date": d, "dueDate": due,
                                             "lines": [{"description": "Tea", "quantity": 1, "unitPrice": amt, "accountId": revenue}]})
        api.call("POST", f"/invoices/{inv['id']}/post")
        invs.append(inv["id"])
    api.call("POST", "/payments", {"type": "AR", "invoiceId": invs[0], "date": "2026-10-01", "amount": 50000,
                                   "paymentMethod": "BANK_TRANSFER", "paymentAccountId": cash})
    for v, d, amt in [("Lanka Hardware", "2026-10-15", 25000), ("Dialog Telecom", "2026-11-05", 8500)]:
        b = api.call("POST", "/bills", {"vendorId": vend[v], "date": d, "dueDate": d,
                                        "lines": [{"description": "Supplies", "quantity": 1, "unitPrice": amt, "accountId": expense}]})
        api.call("POST", f"/bills/{b['id']}/post")
    for d, amt, desc in [("2026-10-20", 12000, "Electricity"), ("2026-11-12", 15000, "Rent")]:
        e = api.call("POST", "/expenses", {"date": d, "amount": amt, "description": desc, "expenseAccountId": expense,
                                           "paymentAccountId": cash, "paymentMethod": "CASH"})
        api.call("POST", f"/expenses/{e['id']}/post")


def ask(api, messages):
    started = time.time()
    r = api.call("POST", "/assistant/chat", {"messages": messages}, stream=True)
    text, tools, cards, first = "", [], [], None
    for line in r:
        line = line.decode().strip()
        if not line:
            continue
        ev = json.loads(line)
        kind = ev.get("type")
        if kind == "text":
            first = first or time.time() - started
            text += ev["text"]
        elif kind == "reset":
            text = ""
        elif kind == "looking":
            tools.append({"tool": ev["tool"], "args": ev.get("args") or {}})
        elif kind == "data":
            cards.append(ev["card"])
        elif kind == "error":
            text += f" [ERROR {ev.get('message')}]"
    total = time.time() - started
    return text.strip(), tools, cards, round(first or total, 1), round(total, 1)


def any_of(alternatives, text):
    return any(a.lower() in text.lower() for a in alternatives.split("|"))


def check(case, answer, tools, cards):
    problems = []
    used = tools[0]["tool"] if tools else None
    want = case.get("tool", "any")
    if want != "any" and used != want:
        problems.append(f"lookup {used or 'none'}, expected {want or 'none'}")
    for k, v in (case.get("args") or {}).items():
        got = tools[0]["args"].get(k) if tools else None
        if str(got).lower() != str(v).lower():
            problems.append(f"{k} = {got!r}, expected {v!r}")
    card_text = json.dumps(cards, ensure_ascii=False)
    for figure in case.get("card", []):
        if figure not in card_text:
            problems.append(f"table lacks {figure}")
    everything = answer + " " + card_text
    for words in case.get("has", []):
        if not any_of(words, everything):
            problems.append(f"answer lacks '{words}'")
    for words in case.get("not", []):
        if any_of(words, answer):
            problems.append(f"answer says '{words}'")
    if "[ERROR" in answer:
        problems.append("error")
    return problems


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("model_dir")
    ap.add_argument("--label", help="name for the result files (default: the model folder's name and the time)")
    ap.add_argument("--keep", action="store_true", help="keep the scratch data folder")
    a = ap.parse_args()
    src = Path(a.model_dir)
    ggufs = sorted(src.glob("*.gguf"))
    if not ggufs or not (src / "tokenizer.json").exists():
        raise SystemExit(f"{src} needs one .gguf file and tokenizer.json")
    if not SERVER.exists():
        raise SystemExit(f"{SERVER} is missing: run  cargo build -p api-server --bin accounting-server")
    label = a.label or f"{src.name}-{datetime.now():%Y%m%d-%H%M}"

    data = Path(tempfile.mkdtemp(prefix="tallycheck-ai-score-"))
    models = data / "models" / "tallycheck-trained"
    models.mkdir(parents=True)
    for target, source in [(models / "model.gguf", ggufs[0]), (models / "tokenizer.json", src / "tokenizer.json")]:
        try:
            os.link(source, target)
        except OSError:
            shutil.copy2(source, target)
    port = free_port()
    env = dict(os.environ, ACCOUNTING_DATA_DIR=str(data), ACCOUNTING_PORT=str(port))
    log = open(data / "server.log", "w", encoding="utf-8")
    server = subprocess.Popen([str(SERVER), "serve"], env=env, stdout=log, stderr=subprocess.STDOUT)
    api = Api(f"http://127.0.0.1:{port}/api")
    try:
        for _ in range(60):
            try:
                api.call("GET", "/auth/first-run")
                break
            except Exception:
                time.sleep(1)
        seed(api)
        print(f"Scoring {ggufs[0].name} with {len(QUESTIONS)} questions (the first one loads the model: 1-3 minutes)...")
        results = []
        for case in QUESTIONS:
            messages = [{"role": "user", "content": m} for m in case.get("chat", [])]
            # A follow-up gets the earlier question's own answer first, as in the app.
            history = []
            for m in messages:
                history.append(m)
                ans, *_ = ask(api, history)
                history.append({"role": "assistant", "content": ans or "Here is what the books show:"})
            answer, tools, cards, first, total = ask(api, history + [{"role": "user", "content": case["q"]}])
            problems = check(case, answer, tools, cards)
            results.append({"q": case["q"], "ok": not problems, "problems": problems, "answer": answer,
                            "lookups": tools, "first_text_s": first, "total_s": total})
            print(f"{'PASS' if not problems else 'FAIL'}  {case['q'][:60]:60}  {first:6.1f}s  {'; '.join(problems)}", flush=True)
    finally:
        server.terminate()
        try:
            server.wait(timeout=20)
        except subprocess.TimeoutExpired:
            server.kill()
        log.close()
        if not a.keep:
            shutil.rmtree(data, ignore_errors=True)

    passed = sum(r["ok"] for r in results)
    later = [r["first_text_s"] for r in results[1:]]
    out = ROOT / "tools" / "ai" / "results"
    out.mkdir(parents=True, exist_ok=True)
    summary = {"label": label, "model": ggufs[0].name, "passed": passed, "total": len(results),
               "score_out_of_10": round(10 * passed / len(results), 1), "first_answer_s": results[0]["first_text_s"],
               "median_later_answer_s": sorted(later)[len(later) // 2] if later else None}
    (out / f"{label}.json").write_text(json.dumps({"summary": summary, "results": results}, ensure_ascii=False, indent=1), encoding="utf-8")
    lines = [f"# AI score: {label}", "", f"Model `{ggufs[0].name}`: **{passed} of {len(results)} passed "
             f"({summary['score_out_of_10']} / 10)**. First answer {summary['first_answer_s']} s; later answers "
             f"{summary['median_later_answer_s']} s (median).", "", "| | Question | Problems | Seconds |", "|---|---|---|---|"]
    for r in results:
        lines.append(f"| {'✅' if r['ok'] else '❌'} | {r['q']} | {'; '.join(r['problems'])} | {r['first_text_s']} |")
    (out / f"{label}.md").write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"\n{passed} of {len(results)} passed ({summary['score_out_of_10']} / 10). Report: {out / (label + '.md')}")


if __name__ == "__main__":
    sys.exit(main())
