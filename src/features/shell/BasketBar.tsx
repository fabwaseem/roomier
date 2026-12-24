// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { Basket } from "@phosphor-icons/react";
import { Button } from "@/components/ui";
import { takeFromBasket } from "@/lib/actions";
import { bytes, plural } from "@/lib/format";
import { useBasket } from "@/lib/queries";
import { useApp } from "@/lib/store";

export function BasketBar() {
  const survey = useApp((s) => s.survey);
  const busy = useApp((s) => s.progress !== null);
  const b = useBasket().data;
  if (!survey || busy || !b || b.items.length === 0) return null;
  return (
    <section
      aria-label="Basket"
      className="flex h-12 shrink-0 items-center gap-3 border-mark border-t-2 bg-raised px-4"
    >
      <Basket size={19} weight="fill" className="text-mark" />
      <p aria-live="polite">
        <span className="font-semibold">{plural(b.items.length, "item")} in the basket</span>
        <span className="figure pl-2 text-ink-2">{bytes(b.bytes)}</span>
      </p>
      <p className="min-w-0 flex-1 truncate text-ink-2">{b.items.map((i) => i.name).join(", ")}</p>
      <Button look="quiet" className="h-8" onClick={() => void takeFromBasket(b.items.map((i) => i.id))}>
        Empty basket
      </Button>
      <Button look="mark" onClick={() => useApp.setState({ review: true })}>
        Review and remove…
      </Button>
    </section>
  );
}
