// A textarea with syntax colours: the text is painted by a <pre> underneath and
// the textarea on top is transparent, so editing stays native. Both must share
// font, padding and wrapping exactly (see `.code-edit` in global.css).
import { useRef, type TextareaHTMLAttributes } from "react";
import { tokenize } from "../lib/highlight.mjs";

export function Highlighted({
  code,
  language,
}: {
  code: string;
  language?: "mimz" | "verilog";
}) {
  return (
    <>
      {tokenize(code, language).map(([cls, text], i) =>
        cls ? (
          <span key={i} className={"tok-" + cls}>
            {text}
          </span>
        ) : (
          text
        ),
      )}
    </>
  );
}

type Props = TextareaHTMLAttributes<HTMLTextAreaElement> & { value: string };

export default function CodeEditor({ className, value, ...rest }: Props) {
  const backdrop = useRef<HTMLPreElement>(null);
  return (
    <div className={"code-edit " + (className ?? "")}>
      <pre ref={backdrop} aria-hidden="true">
        <Highlighted code={value} />
        {/* A trailing newline needs a character after it to take up a line. */}
        {" "}
      </pre>
      <textarea
        {...rest}
        value={value}
        spellCheck={false}
        onScroll={(e) => {
          if (backdrop.current) {
            backdrop.current.scrollTop = e.currentTarget.scrollTop;
          }
        }}
      />
    </div>
  );
}
