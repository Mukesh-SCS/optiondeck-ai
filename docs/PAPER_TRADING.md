# Paper trading

Status: **in progress for Monday P1**.

Intended: SQLite ledger for BUY_TO_OPEN CALL/PUT and SELL_TO_CLOSE, fees/slippage, no short writing, fills clearly simulated, unresolved expiration without fabricated settlement.

Desktop/browser Positions page and trading ticket consume the same ledger. Actual Robinhood fills may be recorded separately and must not mix balances.
