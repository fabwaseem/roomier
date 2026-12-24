// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (C) 2026 Waseem Anjum

import { useQuery } from "@tanstack/react-query";
import { type ReactNode, useState } from "react";
import { Explain } from "@/components/Explain";
import { Button, Dialog, LabelledCheck, Notice, Segmented, Select } from "@/components/ui";
import { attempt, client } from "@/lib/actions";
import { type AppInfo, api, messageOf, type Settings } from "@/lib/ipc";
import { useAppInfo } from "@/lib/queries";
import { useApp } from "@/lib/store";
import { BIN, isWindows } from "@/lib/system";
import { WatchCheck } from "./WatchCheck";

export function SettingsPage() {
  const q = useAppInfo();
  const [rules, setRules] = useState(false);
  if (q.isError) return <Notice title="The settings could not be read">{messageOf(q.error)}</Notice>;
  const info = q.data;
  if (!info) return null;
  const s = info.settings;
  const save = async (part: Partial<Settings>) => {
    const settings = { ...s, ...part };
    client.setQueryData<AppInfo>(["app"], { ...info, settings });
    await attempt(() => api.saveSettings(settings));
    await client.invalidateQueries({ queryKey: ["app"] });
  };
  return (
    <div className="h-full overflow-y-auto bg-paper">
      <div className="max-w-180 px-8 pt-6 pb-12">
        <h1 className="font-semibold text-xl">Settings</h1>
        <Section title="Appearance">
          <Segmented
            label="Theme"
            value={s.theme}
            onChange={(theme) => void save({ theme })}
            options={[
              { value: "system", label: isWindows ? "Same as Windows" : "Same as the system" },
              { value: "light", label: "Light" },
              { value: "dark", label: "Dark" },
            ]}
          />
        </Section>
        <Section title="Surveys">
          <LabelledCheck
            text="Save a snapshot after each survey"
            hint="Lets Roomier show what changed since then. The sample is never saved."
            checked={s.autoSnapshot}
            onChange={(autoSnapshot) => void save({ autoSnapshot })}
          />
          <div className="mt-3 flex items-center gap-3">
            <span>Folders read at once</span>
            <Select
              label="Folders read at once"
              value={s.threads}
              onChange={(threads) => void save({ threads })}
              options={[
                { value: 0, label: "Automatic" },
                { value: 2, label: "2, for hard disks" },
                { value: 4, label: "4" },
                { value: 8, label: "8" },
                { value: 16, label: "16" },
              ]}
            />
          </div>
        </Section>
        {isWindows && (
          <Section title="Daily look">
            <WatchCheck />
            <div className="mt-3 flex flex-wrap items-center gap-x-3 gap-y-2">
              <span>When less than</span>
              <Select
                label="Least free space"
                value={s.watchLowGb}
                onChange={(watchLowGb) => void save({ watchLowGb })}
                options={[5, 10, 20, 50, 100].map((n) => ({ value: n, label: `${n} GB` }))}
              />
              <span>is free, or</span>
              <Select
                label="Space lost in a week"
                value={s.watchLostGb}
                onChange={(watchLostGb) => void save({ watchLostGb })}
                options={[5, 10, 20, 50, 100].map((n) => ({ value: n, label: `${n} GB` }))}
              />
              <span>went within a week</span>
            </div>
          </Section>
        )}
        <Section title="Removing">
          <LabelledCheck
            text="Offer to delete for good in the review"
            hint={`The ${BIN} stays the normal choice. Deleting for good cannot be undone.`}
            checked={s.offerPermanent}
            onChange={(offerPermanent) => void save({ offerPermanent })}
          />
        </Section>
        <Section title="Folder explanations">
          <p className="text-ink-2 text-pretty">
            What Roomier says about known folders comes from one open file. Every entry names its source.
          </p>
          <Button className="mt-2.5" onClick={() => setRules(true)}>
            Read all explanations
          </Button>
        </Section>
        <Section title="Your data">
          <p className="text-ink-2 text-pretty">
            Settings, snapshots and the removal log stay on this computer, in this folder:
          </p>
          <p className="selectable mt-1 break-all">{info.dataDir}</p>
          <div className="mt-2.5 flex flex-wrap gap-2">
            <Button onClick={() => void attempt(() => api.openDataFolder())}>Open data folder</Button>
            <Button
              onClick={async () => {
                const r = await attempt(() => api.exportMyData());
                if (r) useApp.getState().toast(`Exported to ${r.path}`);
              }}
            >
              Export all my data…
            </Button>
            <Button
              disabled={info.recent.length === 0}
              onClick={async () => {
                await attempt(() => api.clearRecent());
                await client.invalidateQueries({ queryKey: ["app"] });
              }}
            >
              Forget recent places
            </Button>
          </div>
        </Section>
        <Section title="About">
          <p>Roomier {info.version}</p>
          <p className="mt-1">
            Made by{" "}
            <button
              type="button"
              onClick={() => void attempt(() => api.openAuthorSite())}
              className="min-h-6 rounded-sm underline underline-offset-2 hover:text-contour"
            >
              Waseem Anjum
            </button>
            . Copyright © 2026.
          </p>
          <p className="mt-1 text-ink-2 text-pretty">
            Free software under the GNU Affero General Public License, version 3 only (AGPL-3.0-only), without
            any warranty. Roomier sends nothing over the network. A link opens in your browser only when you
            press it.
            {info.updates ? "" : " This build does not look for updates."}
          </p>
          <div className="mt-2.5 flex flex-wrap gap-2">
            <Button onClick={() => void attempt(() => api.openSourceCode())}>Source code on GitHub</Button>
            <Button onClick={() => void attempt(() => api.openNotices())}>Third-party notices</Button>
          </div>
          {info.updates && <Updates />}
        </Section>
      </div>
      <Rules open={rules} onClose={() => setRules(false)} />
    </div>
  );
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="mt-6 grid grid-cols-[150px_minmax(0,1fr)] gap-x-6 border-line border-t pt-4">
      <h2 className="font-semibold">{title}</h2>
      <div>{children}</div>
    </section>
  );
}

function Updates() {
  const [found, setFound] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const run = async (work: () => Promise<unknown>) => {
    setBusy(true);
    await attempt(work);
    setBusy(false);
  };
  return found ? (
    <Button className="mt-2.5" busy={busy} onClick={() => void run(() => api.installUpdate())}>
      Install version {found} and restart
    </Button>
  ) : (
    <Button
      className="mt-2.5"
      busy={busy}
      onClick={() =>
        void run(async () => {
          const v = await api.checkForUpdate();
          setFound(v);
          if (!v) useApp.getState().toast("This is the newest version.");
        })
      }
    >
      Look for an update
    </Button>
  );
}

function Rules({ open, onClose }: { open: boolean; onClose: () => void }) {
  const q = useQuery({ queryKey: ["rules"], queryFn: () => api.allRules(), enabled: open });
  const [text, setText] = useState("");
  const words = text.trim().toLowerCase();
  const list = (q.data ?? []).filter(
    (r) => !words || `${r.title} ${r.what} ${r.match.join(" ")}`.toLowerCase().includes(words),
  );
  return (
    <Dialog open={open} onClose={onClose} title="Folder explanations" width="w-180">
      <input
        aria-label="Search the explanations"
        placeholder="Search, for example gradle"
        value={text}
        onChange={(e) => setText(e.target.value)}
        className="h-8 w-full rounded-sm border border-line bg-paper px-2.5 outline-none placeholder:text-ink-2 focus:border-mark"
      />
      <ul className="mt-2 h-[52vh] divide-y divide-line overflow-y-auto pr-3">
        {list.map((r) => (
          <li key={r.id} className="py-3.5">
            <Explain rule={r} />
            <p className="selectable mt-1 font-mono text-ink-2 text-xs">{r.match.join("  ")}</p>
          </li>
        ))}
        {q.data && list.length === 0 && <li className="py-4 text-ink-2">Nothing matches that word.</li>}
      </ul>
    </Dialog>
  );
}
