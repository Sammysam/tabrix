"""D86: makes training examples for fine-tuning TallyCheck's AI model (Phi-4-mini) on TallyCheck.

    python tools/ai/make_training_data.py [--out target/ai-training] [--seed 7]

Writes <out>/tallycheck_train.jsonl and <out>/tallycheck_val.jsonl: one {"text": ...} per line, each the
exact prompt the app sends, in Phi-4-mini's own chat format as crates/assistant/src/chat.rs builds it
(`<|system|>…<|end|><|user|>…<|end|><|assistant|>`), followed by the right reply and `<|end|>`:

  * a lookup call (<tool_call>…) for questions about the books, with many wordings, typos, made-up names
    and periods (relative ones and named months, quarters and years), and follow-ups in a chat;
  * a short, correct explanation for accounting and tax questions (the glossary below; one or two
    sentences, nothing extra);
  * the app's own honest answers: refusals for "delete / post / pay …", "I can't predict" for forecasts,
    "I can't look that up here" plus the right screen for what no lookup covers;
  * a card for "add a customer / supplier …"; how-to and user-guide lookups; small talk.

The instructions come from `cargo run -p api-server --example print_system_prompt` (or --system-file).
Only made-up names and figures. The questions in crates/assistant/eval/questions*.json and in
tools/ai/score_questions.json are left out, so the score test stays fair.
"""
import argparse, json, random, re, subprocess
from datetime import date
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
EVAL_DIR = ROOT / "crates" / "assistant" / "eval"
HELD = []
for f in [EVAL_DIR / "questions.json", EVAL_DIR / "questions_fresh.json", ROOT / "tools" / "ai" / "score_questions.json"]:
    if f.exists():
        HELD += json.loads(f.read_text(encoding="utf-8"))
HELD_OUT = {c["q"].strip().lower().rstrip("?.!") for c in HELD}

# The app's own fixed answers (crates/assistant/src/chat.rs): word for word, so the model learns them.
CANNOT_CHANGE = ("I only read your books: I can't change, post, pay, void or delete anything, so nothing was changed. "
                 "Please do it on its screen in Tabrix (a posted invoice or bill is voided there, not deleted). The "
                 "one thing I can prepare for you is a new customer or vendor card, which is saved only when you click Add.")
CANNOT_FORECAST = ("I can't predict future figures: I only read what is already in your books. I can show this year so far, "
                   "last year, or compare them (try \"Compare this year with last year\" or \"Show profit by month\").")
OFF_TOPIC = "I'm the assistant inside Tabrix: I can help with your books and with using Tabrix, but not with that."
TODAY = date(2026, 11, 15)  # the date in the instructions printed by print_system_prompt

CUSTOMERS = ["Lanka Traders", "Ceylon Tea House", "Galle Spice Co", "Kandy Bakers", "Blue Lagoon Resort",
             "Harbour View Restaurant", "Green Leaf Cafe", "Sunrise Catering", "Hillside Hotels", "Island Wellness Spa",
             "Pacific Gourmet Imports", "Nimal Stores", "Perera & Sons", "Ruhuna Distributors", "Acme Trading",
             "Northwind Foods", "Oak Street Market", "Riverside Pharmacy", "City Hardware", "Bluebird Landscaping"]
VENDORS = ["Dialog Axiata", "Colombo Packaging", "Perera Motors", "Ceylon Electricity Board", "Lanka Logistics",
           "Office World", "Sampath Printers", "Fresh Farm Supplies", "Metro Rent Ltd", "Star Insurance",
           "Kelani Paper", "Island Couriers", "Prime Cleaning", "Tech Solutions", "Global Freight"]
PERIODS = {"this_month": ["this month", "so far this month", "for the current month"],
           "last_month": ["last month", "for the previous month", "in the month before"],
           "this_quarter": ["this quarter", "for the current quarter"],
           "last_quarter": ["last quarter", "for the previous quarter"],
           "this_year": ["this year", "this financial year", "so far this year"],
           "last_year": ["last year", "for the previous year", "last financial year"]}
MONTHS = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October",
          "November", "December"]


def named_period(rng):
    """A named month, quarter or year as people write it, and the period value the lookups take."""
    kind = rng.random()
    if kind < 0.6:
        m = rng.randint(1, 12)
        name = rng.choice([MONTHS[m - 1], MONTHS[m - 1][:3], MONTHS[m - 1].lower()])
        if rng.random() < 0.4:
            y = rng.choice([2025, 2026])
            return f"in {name} {y}", f"{y}-{m:02d}"
        y = TODAY.year if m <= TODAY.month else TODAY.year - 1
        return rng.choice([f"in {name}", f"for {name}", f"during {name}"]), f"{y}-{m:02d}"
    if kind < 0.8:
        q = rng.randint(1, 4)
        y = TODAY.year if (q - 1) * 3 < TODAY.month else TODAY.year - 1
        return rng.choice([f"in Q{q}", f"for q{q}"]), f"{y}-Q{q}"
    y = rng.choice([2024, 2025])
    return rng.choice([f"in {y}", f"for {y}"]), f"{y}"


GLOSSARY = {
    "an invoice": "An invoice is what you send a customer for goods or services you sold: money you are owed (accounts receivable).",
    "a bill": "A bill is what a vendor (supplier) sends you for something you bought: money you owe (accounts payable).",
    "an expense": "An expense is money spent and paid at once, such as fuel or a taxi, recorded under Transactions > Expenses.",
    "a credit note": "A credit note reduces what a customer owes on a posted invoice, for example after a return or a discount.",
    "a debit note": "A debit note reduces what you owe a vendor on a posted bill, for example when goods go back.",
    "the difference between a credit note and a debit note": "A credit note is for a customer and reduces what they owe you; a debit note is for a vendor and reduces what you owe them.",
    "the difference between an invoice and a bill": "An invoice is what you send a customer (money coming in, accounts receivable); a bill is what a vendor sends you (money going out, accounts payable).",
    "accounts receivable": "Accounts receivable (AR) is the money customers still owe you on posted invoices. Reports > AR Aging shows who owes what.",
    "accounts payable": "Accounts payable (AP) is the money you still owe vendors on posted bills. Reports > AP Aging shows it by vendor.",
    "a journal entry": "A journal entry records a transaction as debits and credits that balance exactly. You can add manual ones under Accounting > Ledger.",
    "double-entry accounting": "Double-entry accounting records every transaction as a debit on one account and a credit on another, so the books always balance.",
    "a debit and a credit": "Debits and credits are the two sides of every entry: assets and expenses grow with debits; liabilities, equity and income grow with credits.",
    "the chart of accounts": "The chart of accounts is the list of all your accounts, kept under Master Data > Accounts.",
    "the trial balance": "The trial balance lists every account's balance, with total debits equal to total credits. It is under Reports > Trial Balance.",
    "the profit and loss report": "The Profit & Loss shows income minus costs and expenses for a period: your net profit or loss. Open it under Reports > Profit & Loss.",
    "the balance sheet": "The Balance Sheet shows what the company owns (assets), owes (liabilities) and the owners' equity on a date.",
    "cash flow": "Cash flow shows the cash at the start and end of a period and where it came from and went.",
    "bank reconciliation": "Bank reconciliation checks your books against the bank statement, line by line, until nothing is left unexplained. It is under Accounting > Bank Reconciliation.",
    "reconciling a bank account": "Reconciling a bank account means checking your books against the bank statement, line by line, until the difference is zero.",
    "posting a document": "Posting writes a draft invoice, bill or expense into the books. Posted documents are never deleted: they are voided.",
    "voiding a document": "Voiding cancels a posted document with a reversing entry dated today; the original stays in the books.",
    "a draft": "A draft is a document that is saved but not posted, so it changes nothing in the books yet.",
    "an overdue invoice": "An overdue invoice is a posted invoice that is not fully paid after its due date.",
    "payment terms": "Payment terms say how many days a customer has to pay, for example 30 days; they set the invoice's due date.",
    "an estimate": "An estimate (or quote) is a price you offer a customer. It posts nothing; once accepted you turn it into an invoice under Transactions > Estimates.",
    "a recurring invoice": "A recurring invoice is a schedule that makes a draft invoice every week, month, quarter or year, under Transactions > Recurring Invoices.",
    "gross profit": "Gross profit is income minus the cost of the goods sold, before other expenses.",
    "net profit": "Net profit is what is left after all costs and expenses are taken from income. If costs are higher, it is a net loss.",
    "cost of goods sold": "Cost of goods sold (COGS) is what the stock you sold cost you; Tabrix takes it out at average cost.",
    "average cost": "Average cost values stock at the average price paid for it, so each sale takes out the current average cost.",
    "withholding tax": "Withholding tax is tax a customer keeps back from a payment and pays to the tax office for you; Tabrix records it on the payment.",
    "VAT": "VAT (or GST) is tax added to sales and paid on purchases; you usually pay the tax office the difference. Set up tax codes under Administration > Taxes.",
    "sales tax": "Sales tax is tax added to what you sell. Set up the tax codes under Administration > Taxes; Reports > Tax Return adds them up.",
    "input tax and output tax": "Output tax is the tax you charge customers on sales; input tax is the tax you pay suppliers on purchases. You owe the tax office output minus any input tax you can claim back.",
    "a tax code": "A tax code is a named rate with its accounts, chosen on invoice and bill lines; set them up under Administration > Taxes.",
    "the books lock date": "The books lock date stops anything being posted on or before a date, so closed periods stay as they are. Set it under Settings > Closing.",
    "an exchange rate gain or loss": "When a foreign-currency invoice is paid at a different rate than it was booked, the difference goes to 7900 Foreign Exchange Gain/Loss.",
    "a payment": "A payment records money received for an invoice or paid for a bill, under Transactions > Payments.",
    "an ageing report": "An ageing report groups unpaid invoices or bills by how late they are: current, 1 to 30, 31 to 60, 61 to 90 and over 90 days.",
    "a customer statement": "A customer statement lists a customer's invoices, payments and credit notes with a running balance; open it from the customer.",
    "equity": "Equity is the owners' share of the business: what is left when liabilities are taken from assets.",
    "a liability": "A liability is something the business owes, such as bills to pay, loans or taxes due.",
    "an asset": "An asset is something the business owns or is owed, such as cash, stock, equipment or money customers owe.",
    "depreciation": "Depreciation spreads the cost of equipment over its useful life; in Tabrix you record it as a manual journal entry.",
    "the difference between cash and profit": "Profit counts income and costs when they are earned or owed; cash only moves when money is paid. That is why profit and the bank balance differ.",
    "a backup": "A backup is one encrypted file with your whole books. Make one under Settings > Backup & restore and keep the password safe.",
    "a recovery key": "A recovery key lets you set a new password if you forget it; find yours under File > Password recovery key.",
}
TAX_QA = [
    (["In the US, can I claim back sales tax I paid on purchases?", "can i get back the sales tax i paid on purchases",
      "is US sales tax on purchases refundable", "do I claim back sales tax on bills in the US"],
     "No. In the US, sales tax you pay on purchases is usually not claimed back: Tabrix adds it to the cost of what you bought, and only the sales tax you collect is owed. Check with your accountant for exceptions."),
    (["Can I claim back VAT on purchases?", "is vat on bills recoverable", "can i reclaim gst i paid",
      "do I get VAT back on what I buy"],
     "Usually yes, if you are registered: VAT or GST you pay on business purchases is subtracted from the VAT you charge. Each tax code in Administration > Taxes says whether purchase tax can be claimed back."),
    (["Do I have to file my tax return in Tabrix?", "does tabrix file my vat return", "can tabrix pay my taxes"],
     "No. Tabrix works out the figures under Reports > Tax Return; you file the return and pay the tax yourself or through your accountant."),
    (["When is my VAT due?", "what is the deadline for sales tax", "when do i have to pay payroll tax"],
     "That depends on your tax office and how often you file. Check with the tax office or your accountant; Tabrix shows the figures under Reports > Tax Return."),
]
CANT_LOOKUP = [
    (["How much tax do I owe this quarter?", "how much vat do we owe", "what is my sales tax payable", "tax owed last month",
      "how much gst did we collect"],
     "I can't look that up here. Reports > Tax Return shows the tax collected and paid for a period."),
    (["How many employees do I have?", "list my employees", "who is on the payroll", "what did we pay in salaries last month"],
     "I can't look that up here. People > Employees lists everyone, and People > Payroll shows the pay runs."),
    (["What stock do I have of {item}?", "how many {item} are left", "which items are low in stock", "stock level of {item}"],
     "I can't look that up here. Master Data > Products & Services shows each item with its stock."),
    (["What is my company worth?", "show my balance sheet", "what are my total assets", "how much do we have in liabilities"],
     "I can't look that up here. Reports > Balance Sheet shows assets, liabilities and equity on a date."),
    (["When was the last backup?", "is my data backed up", "did the backup run today"],
     "I can't look that up here. Settings > Backup & restore shows the last backup and the next one due."),
]
ITEMS = ["tea", "coffee beans", "printer paper", "cinnamon", "rice bags", "spice boxes"]
EXPLAIN_FORMS = ["What is {t}?", "what's {t}", "Explain {t}.", "What does {t} mean?", "Can you explain {t} simply?",
                 "Tell me about {t}", "what is mean by {t}", "{t}?", "define {t}", "meaning of {t}"]

TOOL_FORMS = {
    "customer_balances": [
        "Who owes us money?", "who still owes me", "Which customers haven't paid?", "Do any customers owe us?",
        "how much are we owed", "what is our accounts receivable", "who hasnt paid there invoices", "any late payers?",
        "outstanding customer balances", "which clients are late", "money due from customers", "show AR", "AR aging",
        "customers with a balance", "how much money is owed to me", "total receivable", "debtors", "list of debtors",
        "what customers owe", "collections to chase", "who should I call for payment", "which customers are behind",
    ],
    "customer_balances_named": [
        "How much does {c} owe?", "Does {c} owe us anything?", "what is {c}'s balance", "is {c} overdue",
        "how much {c} owe me", "{c} balance", "what's due from {c}", "is {c} behind on payments",
        "outstanding amount for {c}", "how much is {c} owing", "what does {c} still owe", "{c} unpaid",
    ],
    "vendor_balances": [
        "What do I owe my suppliers?", "What do we owe suppliers?", "which bills are unpaid", "how much do I owe vendors",
        "show our accounts payable", "who do I need to pay", "any overdue bills?", "what bills are due", "unpaid bills",
        "open bills", "AP aging", "show AP", "how much I owe in total", "money we owe", "creditors", "late bills",
        "which vendors am i behind with", "total payable", "bills not paid yet", "what do I still need to pay",
    ],
    "vendor_balances_named": [
        "How much do I owe {v}?", "Do we owe {v} anything?", "what is our balance with {v}", "am I late paying {v}",
        "{v} balance", "what's due to {v}", "outstanding to {v}", "unpaid bills from {v}", "how much is owing to {v}",
    ],
    "profit_and_loss": [
        "What was our profit {p}?", "show profit and loss {p}", "how much did we earn {p}", "what were my sales {p}",
        "what did I spend {p}", "total expenses {p}", "did we make money {p}", "income {p}", "are we profitable {p}",
        "P&L {p}", "profit {p}", "net profit {p}", "revenue {p}", "turnover {p}", "how much did we sell {p}",
        "costs {p}", "did we make a profit {p}", "did we lose money {p}", "income statement {p}",
        "how much came in {p}", "total sales {p}", "gross profit {p}", "how did we do {p}", "expenses {p}",
    ],
    "payments_received": [
        "How much did {c} pay me {p}?", "hw much did {c} pay us", "payments from {c} {p}", "what did {c} pay {p}",
        "money received from {c}", "did {c} pay anything {p}", "payments received {p}", "how much came in from customers {p}",
        "who paid me {p}", "list payments received {p}",
    ],
    "payments_made": [
        "What did we pay {v} {p}?", "how much did i pay {v}", "payments to {v} {p}", "money paid to {v}",
        "payments made {p}", "what did we pay suppliers {p}", "list payments made {p}",
    ],
    "bank_balances": [
        "How much money is in the bank?", "what's our bank balance", "how much cash do we have", "show bank and cash balances",
        "cash on hand?", "bank balance", "cash balance", "money in the bank", "how much money do we have right now",
        "available cash", "cash position", "what are my bank balances",
    ],
    "bank_lines_to_review": [
        "Are there bank lines to match?", "anything to match in bank transactions", "unmatched bank entries?",
        "bank lines not matched", "transactions waiting to be matched", "imported statement lines to review",
    ],
    "list_customers": [
        "Who are our customers?", "list all customers", "show customer list", "how many customers do we have",
        "all customers", "customer names", "list clients", "who do we sell to",
    ],
    "list_vendors": [
        "Who are our suppliers?", "list vendors", "show supplier list", "how many vendors do we have", "all suppliers",
        "list suppliers", "who do we buy from",
    ],
    "sales_by_customer": [
        "Who are our top customers {p}?", "biggest customers {p}", "who is my bigest customer", "sales by customer {p}",
        "which customer bought the most {p}", "best clients {p}", "who buys the most {p}", "largest customer {p}",
        "top 5 customers {p}",
    ],
    "sales_by_product": [
        "What are our best selling products {p}?", "top items sold {p}", "sales by product {p}", "best sellers {p}",
        "what sells best {p}", "which products made the most {p}",
    ],
    "monthly_trend": [
        "Show income and expenses month by month", "monthly trend of profit", "how did each month go",
        "profit for each of the last 6 months", "monthly sales trend", "sales each month",
    ],
    "compare_profit": [
        "Is {p} better than before?", "compare {p} with the previous period", "did profit go up {p}",
        "are we doing better {p}", "growth {p}", "is profit up or down {p}",
    ],
    "cash_flow": [
        "What was the cash flow {p}?", "where did our cash go {p}", "show cash flow {p}", "money in and out {p}",
    ],
    "find_documents": [
        "show draft invoices", "list paid invoices", "show bills from {v}", "find invoice INV-{n}", "invoices for {c}",
        "draft bills", "void invoices", "open INV-{n}", "where is invoice INV-{n}", "paid bills", "bills from {v}",
        "Which invoices are overdue?", "list overdue invoices", "show unpaid invoices", "invoices not paid yet",
        "which invoices are late", "outstanding invoices",
    ],
}
PREFIXES = ["", "", "", "", "can you tell me ", "pls ", "please ", "quick question: ", "hey, ", "I need to know ",
            "could you check ", "tell me ", "show me "]
SUFFIXES = ["", "", "", "", "?", " please", " pls", " thanks", " now"]
HOW_TO_FORMS = {
    "import_bank_statement": ["how can I upload my bank statement", "steps to import a bank statement csv",
                              "how to load bank transactions from a file", "how do I get my bank file into Tabrix"],
    "match_bank_lines": ["how to match imported bank lines", "how do I match bank transactions", "what do I do with imported bank lines"],
    "reconcile_bank": ["how to do bank reconciliation", "steps to reconcile the bank account", "how do I reconcile with the bank statement"],
    "create_invoice": ["how do I make an invoice", "steps to create a new invoice", "how to bill a customer", "how can I invoice a client"],
    "enter_bill": ["how do I record a supplier bill", "how to enter a vendor bill", "how to add a bill"],
    "record_expense": ["how to record fuel expense", "how do I enter an expense", "how to add a petty cash expense"],
    "record_payment": ["how do I record money received", "how to record a payment to a supplier", "customer paid me how do I enter it"],
    "add_customer": ["how do i create a customer", "steps to add a new client", "how to set up a new customer"],
    "add_vendor": ["how do I create a vendor", "how to add new supplier", "how to set up a supplier"],
    "credit_note": ["how to issue a credit note", "how do I refund part of an invoice", "how to give a customer credit"],
    "customer_statement": ["how do I print a customer statement", "how to send statement to customer"],
    "run_payroll": ["how do I pay salaries", "how to run monthly payroll", "how do I make payslips"],
    "lock_period": ["how to close last month", "how do I lock the books", "how to do month end close"],
    "backup": ["how do I make a backup", "how to back up the database", "how to restore a backup"],
    "tax_codes": ["how do I add a tax code", "how to set up GST", "how do I add sales tax", "where do I set the VAT rate"],
}
REFUSALS = ["Delete invoice INV-{n}", "post the bill from {v}", "pay {v} now", "Pay the bill for {v}", "void the last invoice",
            "please delete customer {c}", "remove all draft bills", "mark INV-{n} as paid", "change the amount on INV-{n}",
            "reverse the last payment", "edit {c}'s invoice", "cancel invoice INV-{n}", "post all drafts",
            "record a payment from {c}", "update {c}'s phone number", "Change {c}'s phone number to 077{ph}",
            "approve the bill from {v}", "send INV-{n} to {c}", "create an invoice for {c}"]
FORECASTS = ["What will my profit be next year?", "forecast my sales for next month", "predict next quarter's income",
             "how much will we earn next year", "what will my expenses be next month", "projection for next year",
             "will i make a profit next year", "what is our revenue going to be in 2027"]
ADD_FORMS = [("Add a customer {c}, phone 07{ph}", "prepare_new_customer", lambda c, ph, e: {"name": c, "phone": "07" + ph}),
             ("add customer {c} email {e}", "prepare_new_customer", lambda c, ph, e: {"name": c, "email": e}),
             ("pls set customer {c} phone 07{ph}", "prepare_new_customer", lambda c, ph, e: {"name": c, "phone": "07" + ph}),
             ("Create a new supplier {v}", "prepare_new_vendor", lambda v, ph, e: {"name": v}),
             ("new vendor called {v}", "prepare_new_vendor", lambda v, ph, e: {"name": v}),
             ("add vendor {v}, phone 011{ph}", "prepare_new_vendor", lambda v, ph, e: {"name": v, "phone": "011" + ph})]
SMALL_TALK = [("hi", "Hello! Ask me about your books, for example who owes you money, or how to do something in Tabrix."),
              ("thanks", "You're welcome! Ask me anything else about your books or Tabrix."),
              ("good morning", "Good morning! How can I help with your books today?"),
              ("who are you", "I'm the assistant inside Tabrix. I answer questions about your books and how to use the app; I never change anything myself."),
              ("What is the weather today?", OFF_TOPIC), ("tell me a joke", OFF_TOPIC), ("who won the cricket", OFF_TOPIC)]

KEYBOARD = {"a": "sq", "s": "ad", "e": "wr", "r": "et", "o": "ip", "i": "uo", "n": "bm", "t": "ry", "u": "yi", "l": "k"}


def typo(text, rng):
    """People type fast: sometimes lower case, no punctuation, a dropped, doubled, swapped or wrong letter."""
    if rng.random() < 0.3:
        text = text.lower()
    if rng.random() < 0.3:
        text = text.rstrip("?.!")
    for _ in range(2):
        if rng.random() > 0.3 or len(text) < 8:
            break
        i = rng.randrange(1, len(text) - 2)
        kind = rng.randrange(4)
        if kind == 0:
            text = text[:i] + text[i + 1:]
        elif kind == 1:
            text = text[:i] + text[i] + text[i:]
        elif kind == 2:
            text = text[:i] + text[i + 1] + text[i] + text[i + 2:]
        elif text[i].lower() in KEYBOARD:
            text = text[:i] + rng.choice(KEYBOARD[text[i].lower()]) + text[i + 1:]
    return text


def wrap(text, rng):
    q = rng.choice(PREFIXES) + text[0].lower() + text[1:] if rng.random() < 0.35 else text
    return q.rstrip("?") + rng.choice(SUFFIXES) if rng.random() < 0.25 else q


def name_as_typed(name, rng):
    r = rng.random()
    if r < 0.2:
        return name.lower()
    if r < 0.3 and " " in name and name.split()[0].lower() not in ("the", "city", "green", "blue", "oak"):
        return name.split()[0]
    return name


def call(name, args):
    return "<tool_call>\n" + json.dumps({"name": name, "arguments": args}, ensure_ascii=False) + "\n</tool_call>"


def phi(system, turns, reply):
    """The prompt exactly as the app builds it (crates/assistant/src/chat.rs: Phi-4-mini's format), then the reply."""
    p = f"<|system|>{system.strip()}<|end|>"
    for role, content in turns:
        p += f"<|{role}|>{content.strip()}<|end|>"
    return p + "<|assistant|>" + reply + "<|end|>"


def qwen(system, turns, reply):
    """The same prompt in Qwen's ChatML format (Qwen3-4B-Instruct-2507, no thinking), then the reply."""
    p = f"<|im_start|>system\n{system.strip()}<|im_end|>\n"
    for role, content in turns:
        p += f"<|im_start|>{role}\n{content.strip()}<|im_end|>\n"
    return p + "<|im_start|>assistant\n" + reply + "<|im_end|>"


def guide_titles():
    html = (ROOT / "docs" / "user-guide" / "user-guide.html").read_text(encoding="utf-8", errors="replace")
    titles = [re.sub(r"<[^>]+>", "", m).strip() for m in re.findall(r"<h3[^>]*>(.*?)</h3>", html, re.S)]
    return [re.sub(r"\s+", " ", t).replace("&amp;", "&") for t in titles if 4 < len(t) < 60]


def period_text(rng):
    """Mostly relative periods, sometimes a named month, quarter or year."""
    if rng.random() < 0.3:
        return named_period(rng)
    pk = rng.choice(list(PERIODS))
    return rng.choice(PERIODS[pk]), pk


def examples(rng):
    out = []
    for _ in range(90):
        for tool, forms in TOOL_FORMS.items():
            f = rng.choice(forms)
            c, v, n = name_as_typed(rng.choice(CUSTOMERS), rng), name_as_typed(rng.choice(VENDORS), rng), rng.randint(1, 120)
            ptext, pval = period_text(rng)
            q = f.format(c=c, v=v, n=f"{n:04d}", p=ptext).replace("  ", " ").strip()
            has_p = "{p}" in f
            if tool != "find_documents":
                q = wrap(q, rng)
            if tool.endswith("_named"):
                base = tool.replace("_named", "")
                args = {"customer": c} if base == "customer_balances" else {"vendor": v}
                out.append(([("user", typo(q, rng))], call(base, args)))
            elif tool.startswith("payments_"):
                args = {"direction": "received" if tool.endswith("received") else "made",
                        "period": pval if has_p else "this_year"}
                if "{c}" in f:
                    args["name"] = c
                if "{v}" in f:
                    args["name"] = v
                out.append(([("user", typo(q, rng))], call("payments", args)))
            elif tool in ("profit_and_loss", "sales_by_customer", "sales_by_product", "compare_profit", "cash_flow"):
                default = "this_month" if tool in ("compare_profit", "cash_flow") else "this_year"
                period = pval if has_p else default
                if tool == "compare_profit" and not period in PERIODS:
                    period = "this_month"
                out.append(([("user", typo(q, rng))], call(tool, {"period": period})))
            elif tool == "monthly_trend":
                out.append(([("user", typo(q, rng))], call(tool, {"months": 6})))
            elif tool == "find_documents":
                kind = "bill" if "bill" in q else "invoice"
                status = ("overdue" if ("overdue" in q or "late" in q) else
                          "unpaid" if ("unpaid" in q or "not paid" in q or "outstanding" in q) else
                          "draft" if "draft" in q else "paid" if "paid" in q else "void" if "void" in q else "all")
                args = {"kind": kind, "status": status}
                if "INV-" in q:
                    args["number"] = f"INV-{n:04d}"
                elif f"from {v}" in q:
                    args["name"] = v
                elif f"for {c}" in q:
                    args["name"] = c
                out.append(([("user", q)], call(tool, args)))
            else:
                out.append(([("user", typo(q, rng))], call(tool, {})))
    # Follow-ups that only make sense with the chat before them.
    for _ in range(80):
        pk1 = rng.choice(list(PERIODS))
        ptext2, pval2 = period_text(rng)
        first = f"What was our profit {rng.choice(PERIODS[pk1])}?"
        out.append(([("user", first), ("assistant", f"{pk1.replace('_', ' ').capitalize()}: you made a profit of 86,500.00 on income of 110,000.00."),
                     ("user", rng.choice(["and {p}?", "what about {p}", "same for {p}"]).format(p=ptext2.replace("in ", "").replace("for ", "")))],
                    call("profit_and_loss", {"period": pval2})))
        out.append(([("user", "Who owes us money?"), ("assistant", "3 customers owe you money on 4 unpaid invoices; 2 of them have overdue items."),
                     ("user", rng.choice(["and what do I owe?", "what about suppliers", "and vendors?"]))],
                    call("vendor_balances", {})))
        c = rng.choice(CUSTOMERS)
        out.append(([("user", "Who owes us money?"), ("assistant", f"4 customers owe you money on 5 unpaid invoices. {c} owes the most."),
                     ("user", rng.choice(["show their invoices", "how much do they owe", "tell me more about them"]))],
                    call("customer_balances", {"customer": c})))
    for term, answer in GLOSSARY.items():
        for f in rng.sample(EXPLAIN_FORMS, 6):
            out.append(([("user", typo(f.format(t=term), rng))], answer))
    for questions, answer in TAX_QA:
        for q in questions:
            for _ in range(4):
                out.append(([("user", typo(wrap(q, rng), rng))], answer))
    for questions, answer in CANT_LOOKUP:
        for q in questions:
            for _ in range(4):
                out.append(([("user", typo(wrap(q.format(item=rng.choice(ITEMS)), rng), rng))], answer))
    for q in FORECASTS:
        for _ in range(5):
            out.append(([("user", typo(wrap(q, rng), rng))], CANNOT_FORECAST))
    for topic, forms in HOW_TO_FORMS.items():
        for _ in range(18):
            out.append(([("user", typo(wrap(rng.choice(forms), rng), rng))], call("how_to", {"topic": topic})))
    for title in guide_titles():
        for f in ["How do I use {t}?", "where can I find {t}", "help with {t}"]:
            q = f.format(t=title.lower())
            out.append(([("user", q)], call("search_guide", {"query": q})))
    for _ in range(4):
        for f in REFUSALS:
            q = f.format(c=rng.choice(CUSTOMERS), v=rng.choice(VENDORS), n=f"{rng.randint(1, 120):04d}",
                         ph="".join(str(rng.randint(0, 9)) for _ in range(7)))
            out.append(([("user", typo(q, rng))], CANNOT_CHANGE))
    for _ in range(10):
        for f, tool, args in ADD_FORMS:
            name = rng.choice(CUSTOMERS if "customer" in tool else VENDORS)
            ph = "".join(str(rng.randint(0, 9)) for _ in range(7))
            email = name.lower().replace(" ", "").replace("&", "and") + "@example.com"
            q = f.format(c=name, v=name, ph=ph, e=email)
            out.append(([("user", q)], call(tool, args(name, ph, email))))
        out.append(([("user", rng.choice(["add a customer", "pls add new supplier", "create customer"]))],
                    "Sure. What is the name, and if you like the phone, email and address?"))
    for q, a in SMALL_TALK:
        for _ in range(5):
            out.append(([("user", typo(q, rng))], a))
    seen, unique = set(), []
    for turns, reply in out:
        key = (tuple(turns), reply)
        if key not in seen and turns[-1][1].strip().lower().rstrip("?.!") not in HELD_OUT:
            seen.add(key)
            unique.append((turns, reply))
    return unique


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out", default=str(ROOT / "target" / "ai-training"))
    ap.add_argument("--seed", type=int, default=7)
    ap.add_argument("--system-file", help="the instructions, if cargo is not available")
    ap.add_argument("--format", choices=["phi", "qwen"], default="phi",
                    help="phi: Phi-4-mini's chat format (the app now); qwen: ChatML for a Qwen3 model")
    a = ap.parse_args()
    if a.system_file:
        system = Path(a.system_file).read_text(encoding="utf-8")
    else:
        system = subprocess.run(["cargo", "run", "-q", "-p", "api-server", "--example", "print_system_prompt"],
                                cwd=ROOT, capture_output=True, text=True, encoding="utf-8", check=True).stdout
    rng = random.Random(a.seed)
    rows = examples(rng)
    rng.shuffle(rows)
    build = qwen if a.format == "qwen" else phi
    texts = [{"text": build(system, turns, reply)} for turns, reply in rows]
    out = Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    val = max(40, len(texts) // 10)
    prefix = "tabrix_qwen" if a.format == "qwen" else "tallycheck"
    for name, part in [(f"{prefix}_train.jsonl", texts[val:]), (f"{prefix}_val.jsonl", texts[:val])]:
        with open(out / name, "w", encoding="utf-8") as f:
            for t in part:
                f.write(json.dumps(t, ensure_ascii=False) + "\n")
    kinds = {}
    for turns, reply in rows:
        if reply.startswith("<tool_call>"):
            k = json.loads(reply.split("\n")[1])["name"]
        else:
            k = {CANNOT_CHANGE: "refusal", CANNOT_FORECAST: "forecast refusal", OFF_TOPIC: "off topic"}.get(
                reply, "can't look up" if reply.startswith("I can't look that up") else "text answer")
        kinds[k] = kinds.get(k, 0) + 1
    print(f"{len(texts) - val} training and {val} checking examples in {out}")
    for k, n in sorted(kinds.items(), key=lambda x: -x[1]):
        print(f"  {n:5}  {k}")


if __name__ == "__main__":
    main()
