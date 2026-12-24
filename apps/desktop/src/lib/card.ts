/**
 * The NFC card tied to a motorcycle, reduced to one spelling.
 *
 * A reader is a keyboard as far as the computer is concerned: it types the
 * card's uid into whatever field has the cursor and presses Enter. What it
 * types depends on the reader — `04 A2 2B 9C`, `04:a2:2b:9c`, `04a22b9c` are
 * all the same card — and a person retyping one from the back of a card adds
 * its own spacing. All of them must find the same factor, so separators go and
 * case is settled here.
 *
 * Mirrors `normalize_card_uid` in crates/nano-core/src/api/invoices.rs. The two
 * must agree: the browser stores what this returns, and the database searches
 * for what the other returns.
 */
export function normalizeCardUid(raw: string): string {
  return raw.replace(/[^0-9a-zA-Z]/g, "").toUpperCase();
}

/**
 * Whether a string looks like a card uid rather than a name or a telephone
 * number — used only to word a message, never to decide what to search for.
 */
export function looksLikeCardUid(raw: string): boolean {
  const uid = normalizeCardUid(raw);
  return uid.length >= 6 && /^[0-9A-F]+$/.test(uid);
}
