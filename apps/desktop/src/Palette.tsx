import { useState } from "react";

export type Command = { name: string; run: () => void };

export function Palette({ commands, close }: { commands: Command[]; close: () => void }) {
  const [query, setQuery] = useState("");
  const [index, setIndex] = useState(0);
  const found = commands.filter((c) => query.toLowerCase().split(/\s+/).every((word) => c.name.toLowerCase().includes(word)));
  const choose = (c?: Command) => {
    if (!c) return;
    close();
    c.run();
  };
  return (
    <div className="scrim" onClick={close}>
      <div className="palette" role="dialog" aria-modal="true" aria-label="Command palette" onClick={(e) => e.stopPropagation()}>
        <input
          autoFocus
          aria-label="Search commands"
          placeholder="Type a command"
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
            setIndex(0);
          }}
          onKeyDown={(e) => {
            if (e.key === "Escape") close();
            if (e.key === "Enter") choose(found[index]);
            if (e.key === "ArrowDown") setIndex(Math.min(found.length - 1, index + 1));
            if (e.key === "ArrowUp") setIndex(Math.max(0, index - 1));
          }}
        />
        <div className="results" role="listbox">
          {found.map((c, i) => (
            <button key={c.name} role="option" aria-selected={i === index} onClick={() => choose(c)}>
              {c.name}
            </button>
          ))}
          {!found.length && <p className="empty">No matching command.</p>}
        </div>
      </div>
    </div>
  );
}
