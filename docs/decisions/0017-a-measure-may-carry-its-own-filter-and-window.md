# 0017. A measure may carry its own filter and window

| | |
|---|---|
| Date | 15 December 2026 |
| Status | Proposed with M8's design (`../design/m8-shop-track.md`, section 8.2); decided when that design merges |
| Concerns | The reporting model (P1-07, 0041 to 0045; decision 0013); the fashion pack (P1-06) |

## Context

M7's measures are an aggregate of one column with a sign, or an expression over other measures. Which accounts and which
days they cover is the question's: its filters and its one period. Sell-through needs three quantities in one answer,
each over different accounts or days: units sold and received in the period, and units on hand at its start. Weeks of
cover needs the last four weeks' sales beside today's stock. Neither can be one measure.

## Decision

A measure may have two optional parts, held as words like the rest of the model (0013):

1. **A fixed filter** on a grouping value of its subject, e.g. `account in (customers)` or `account_kind = quantity`. It is
   joined to the question's filters with AND, never replacing them.
2. **A window:** `period` (the default), `before_period` (from the beginning to the period's start), or `trailing:<n>d`
   (the n days ending at the period's end).

## Consequences

- A pack defines sell-through, size curves and weeks of cover as data. No pack brings code.
- A person limited to one shop still sees that shop only: a fixed filter can narrow a question, never widen it.
- A measure with a window answers one figure per question. Grouping by day over a trailing window is not offered in M8.

## What was considered and not chosen

- **Sell-through as a subject (a view) of its own.** Code for one pack's measure, and the next pack's measure would need
  another.
- **Three questions joined by the caller.** The agent and every page would have to know how to join them, and each would
  get it slightly differently.
