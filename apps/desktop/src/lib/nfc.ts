import { useEffect, useRef } from "react";

import { rpc } from "./api";

/**
 * Watch the card reader and call back when a card is put on it.
 *
 * Only PC/SC readers need this. A keyboard-style reader types into whatever
 * field has the cursor and this hook never fires — which is correct, and is
 * why both ways of getting a number in are left working side by side.
 *
 * Polling, because PC/SC has no event this side of a blocking wait, and a
 * blocking wait on the single command thread would stop the whole program
 * while the counter is empty. Once a second is quick enough that a clerk sets
 * the card down and it is already read, and slow enough to cost nothing.
 *
 * The same card is reported once. Readers answer for as long as a card is
 * sitting there, and a customer's card may rest on the desk through a whole
 * conversation; without this the factor would reopen every second.
 */
export function useCardReader(onCard: (uid: string) => void, enabled = true) {
  // Held in a ref so changing the callback — which a component does on every
  // render — does not restart the timer and lose the de-duplication.
  const cb = useRef(onCard);
  cb.current = onCard;

  useEffect(() => {
    if (!enabled) return;
    let stopped = false;
    let last: string | null = null;
    let busy = false;

    const tick = async () => {
      // A reader can take longer than the interval. Overlapping reads would
      // queue up behind each other and the program would fall further behind
      // the longer it stayed open.
      if (busy || stopped) return;
      busy = true;
      try {
        const out = await rpc<{ uid: string | null }>("nfc.read");
        if (stopped) return;
        if (out.uid) {
          if (out.uid !== last) {
            last = out.uid;
            cb.current(out.uid);
          }
        } else {
          // Card lifted: the next one counts, even the same one again.
          last = null;
        }
      } catch {
        // No reader, no smart-card service, no permission. All ordinary on a
        // shop computer, and none of them worth a message on a screen a clerk
        // is trying to work on.
      } finally {
        busy = false;
      }
    };

    const id = setInterval(tick, 1000);
    void tick();
    return () => {
      stopped = true;
      clearInterval(id);
    };
  }, [enabled]);
}
