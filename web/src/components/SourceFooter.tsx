import { resolveSourceUrl } from "../config/source";

export function SourceFooter() {
  return (
    <footer className="np-source-footer">
      Nomidocloud Password is free software under AGPL-3.0.{" "}
      <a href={resolveSourceUrl()} target="_blank" rel="noopener noreferrer">
        Source code
      </a>
    </footer>
  );
}
