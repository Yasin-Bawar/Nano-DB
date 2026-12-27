# One application

**Status:** accepted · **Date:** 2026-12-15 · supersedes [001](001-two-applications-one-core.md)

## What was asked for

One window for the whole business: writing a factor and running the store
house in the same application, with one list of users and one place to
administer it.

## The situation we started from

Two Tauri shells over one core, kept apart by `Domain`: an entity belonged to
`Sales` or to `Stock`, and each build created, synchronized and dispatched only
its own, plus `Shared`. Two frontends that were one codebase copied — of the 42
files both carried, 31 differed only in line endings.

Online, the two halves lived apart as well: the invoices in `public`, reached
by a direct PostgreSQL connection, and the warehouse in `stock`, reached by
plpgsql sync functions with Supabase's publishable key.

## The decision

One application, `apps/desktop`, opened with a third `Domain` value — `All` —
which is a value an application is opened with and never an entity's own
domain. The registry still records where each table belongs; `belongs_to`
simply stops filtering.

Both halves live in `public` and are reached by the direct PostgreSQL
transport. The `stock` schema and its sync functions are left in place,
unused: nothing is lost and the choice can be revisited.

`apps/parts` is removed. Its screens, prints and tests moved across untouched.

## Why not keep two applications that are identical

It was considered, so that a computer with the warehouse application installed
would keep its own data directory and gain the sales screens through an
ordinary update. It was rejected: two installers that are the same application
is a thing to explain forever, and the only data it would have protected was on
one development machine.

A warehouse database that predates this decision is not opened by the merged
application — it has a different data directory and its own key. The files are
untouched on disk and the key is still in the credential store, so such a
database can be recovered deliberately if one turns out to matter.

## What this costs

The guard that an entity of one domain could never be read by the other
application is gone. It was never the real protection — permissions are — but
it did mean a mistake in one half could not reach the other's tables. Two
places relied on it without saying so, and both were found and fixed when
`Domain::All` was introduced; the one that mattered would have let a customer
who owed money on a counter sale be deleted.
