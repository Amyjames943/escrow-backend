# Comment commands

Commands are read from the **first line** of an issue comment. Anything after that line is ignored.

## `/bounty <amount> [USDC|XLM] [<days>d]`

Places a funding request on an open issue. Creates a signed funding link valid for 24 hours.

```
/bounty 50 USDC 14d
```

- Amount is required (for example `50` or `5.5`).
- Token defaults to USDC; pass `XLM` to request XLM.
- Duration defaults to 14 days.
- Needs write access on the repository.

## `/bounty topup <amount>`

Raises an **open** bounty. Creates a signed funding link like the original funding command.

```
/bounty topup 25
```

- Reuses the same amount parser as `/bounty`.
- Rejected when the bounty is not open (or missing).
- The reply shows the new total if the top-up is funded and how much more can still be added (up to the per-bounty maximum).
- Needs write access on the repository.

## `/bounty review`

Requests an AI review of a pull request linked to a bounty. PRs only; needs write access.

## `/bounty dispute <reason>`

Flags a problem on a bountied issue. Only the maintainer or an author of a linked PR can open a dispute.

## `/bounty help`

Shows the command list.
