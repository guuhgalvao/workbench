import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import App from "./App";
import "./index.css";

const queryClient = new QueryClient({
  defaultOptions: { queries: { refetchOnWindowFocus: true, retry: false, staleTime: 10_000 } },
});

const root = createRoot(document.getElementById("root")!);

// The review sheets of the browser mode (src/dev), never in the app.
if (import.meta.env.DEV && new URLSearchParams(location.search).get("sheet") === "icons") {
  const { IconSheet } = await import("./dev/IconSheet");
  document.documentElement.classList.add("no-mica");
  root.render(<IconSheet />);
} else {
  root.render(
    <StrictMode>
      <QueryClientProvider client={queryClient}>
        <App />
      </QueryClientProvider>
    </StrictMode>,
  );
}
