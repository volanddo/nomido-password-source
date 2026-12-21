import App from "./App";
import { SourceFooter } from "./components/SourceFooter";

export function AppShell() {
  return (
    <>
      <div className="np-app-view">
        <App />
      </div>
      <SourceFooter />
    </>
  );
}
