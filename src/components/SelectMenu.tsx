import { useEffect, useId, useRef, useState, type KeyboardEvent } from "react";
import { Check, ChevronDown } from "lucide-react";

type Option<Value extends string> = { value: Value; label: string; lang?: string };

export function SelectMenu<Value extends string>({ label, value, options, onChange, className = "", embedded = false }: {
  label: string;
  value: Value;
  options: readonly Option<Value>[];
  onChange: (value: Value) => void;
  className?: string;
  embedded?: boolean;
}) {
  const id = useId();
  const trigger = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const search = useRef({ keys: "", time: 0 });
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(0);
  const selected = options.findIndex((option) => option.value === value);

  const position = () => {
    const anchor = trigger.current;
    const menu = list.current;
    if (!anchor || !menu) return;
    const bounds = anchor.getBoundingClientRect();
    const width = Math.min(window.innerWidth - 16, Math.max(152, bounds.width));
    const below = window.innerHeight - bounds.bottom - 14;
    const above = bounds.top - 14;
    const up = below < Math.min(menu.scrollHeight + 2, 248) && above > below;
    const alignRight = embedded || bounds.left + width + 8 > window.innerWidth;
    menu.dataset.side = up ? "top" : "bottom";
    menu.style.setProperty("--select-origin-x", alignRight ? "right" : "left");
    Object.assign(menu.style, {
      width: width + "px",
      left: Math.max(8, Math.min(alignRight ? bounds.right - width : bounds.left, window.innerWidth - width - 8)) + "px",
      top: up ? "auto" : bounds.bottom + 6 + "px",
      bottom: up ? window.innerHeight - bounds.top + 6 + "px" : "auto",
      maxHeight: Math.min(248, Math.max(0, up ? above : below)) + "px",
    });
  };

  useEffect(() => {
    if (!open) return;
    const keepAnchored = (event: Event) => {
      if (event.target !== list.current) position();
    };
    window.addEventListener("resize", keepAnchored);
    window.addEventListener("scroll", keepAnchored, true);
    return () => {
      window.removeEventListener("resize", keepAnchored);
      window.removeEventListener("scroll", keepAnchored, true);
    };
  }, [open, embedded]);

  useEffect(() => {
    if (open) list.current?.children[active]?.scrollIntoView({ block: "nearest" });
  }, [active, open]);

  const show = (index: number) => {
    list.current?.showPopover();
    position();
    setActive(index);
    setOpen(true);
  };

  const close = () => {
    list.current?.hidePopover();
    setOpen(false);
  };

  const choose = (index: number) => {
    const option = options[index];
    if (!option) return;
    close();
    trigger.current?.focus({ preventScroll: true });
    if (option.value !== value) onChange(option.value);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLButtonElement>) => {
    const last = options.length - 1;
    switch (event.key) {
      case "Tab": if (open) close(); return;
      case "Escape": if (open) { event.preventDefault(); event.stopPropagation(); close(); } return;
      case "ArrowDown":
      case "ArrowUp":
        event.preventDefault();
        if (open) setActive((current) => Math.max(0, Math.min(last, current + (event.key === "ArrowDown" ? 1 : -1))));
        else show(Math.max(0, selected));
        return;
      case "Home":
      case "End":
        event.preventDefault();
        if (open) setActive(event.key === "Home" ? 0 : last);
        else show(event.key === "Home" ? 0 : last);
        return;
      case "Enter":
      case " ":
        event.preventDefault();
        if (open) choose(active);
        else show(Math.max(0, selected));
        return;
      default:
        if (event.key.length !== 1 || event.ctrlKey || event.metaKey || event.altKey) return;
        const now = Date.now();
        const key = event.key.toLocaleLowerCase();
        const keys = now - search.current.time < 650 ? search.current.keys + key : key;
        search.current = { keys, time: now };
        const match = options.findIndex((option) => option.label.toLocaleLowerCase().startsWith(keys));
        if (match < 0) return;
        event.preventDefault();
        if (open) setActive(match);
        else show(match);
    }
  };

  return (
    <>
      <button ref={trigger} type="button" role="combobox" aria-label={label} aria-expanded={open} popoverTarget={id}
        aria-controls={id} aria-describedby={id + "-value"} aria-activedescendant={open ? id + "-" + active : undefined}
        className={"select-menu-trigger " + (embedded ? "select-menu-embedded " : "") + className}
        onKeyDown={onKeyDown} onClick={(event) => {
          event.preventDefault();
          if (open) close();
          else show(Math.max(0, selected));
        }}>
        <span id={id + "-value"} className="truncate" lang={options[selected]?.lang}>{options[selected]?.label}</span>
        <ChevronDown className="select-menu-chevron" aria-hidden />
      </button>
      <div ref={list} id={id} role="listbox" aria-label={label} aria-hidden={!open} popover="auto"
        className="select-menu-list" onToggle={() => setOpen(list.current?.matches(":popover-open") ?? false)}>
        {options.map((option, index) => (
          <div key={option.value} id={id + "-" + index} role="option" aria-selected={index === selected}
            data-active={index === active} className="select-menu-option" lang={option.lang}
            onMouseDown={(event) => event.preventDefault()} onMouseMove={() => setActive(index)} onClick={() => choose(index)}>
            <span className="break-words min-w-0">{option.label}</span>
            {index === selected && <Check className="size-3.5 shrink-0" aria-hidden />}
          </div>
        ))}
      </div>
    </>
  );
}
