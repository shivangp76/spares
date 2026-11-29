import { Component, lazy, Suspense, useEffect, type ErrorInfo, type ReactNode } from "react";
import { Navigate, Outlet, Route, Routes } from "react-router-dom";

import { AskDialogHost } from "./components/AskDialog";
import Navbar from "./components/Navbar";
import Skeleton from "./components/Skeleton";
import { DEMO } from "./demo";
import { useAuth } from "./hooks/useAuth";
import { startWebPreferences } from "./webPreferences";

// Pages are loaded on demand so a page doesn't wait for the others' code, e.g. the note editor
const CardsPage = lazy(() => import("./pages/CardsPage"));
const ConflictsPage = lazy(() => import("./pages/ConflictsPage"));
const GraphPage = lazy(() => import("./pages/GraphPage"));
const HistoryPage = lazy(() => import("./pages/HistoryPage"));
const ImageOcclusionPage = lazy(() => import("./pages/ImageOcclusionPage"));
const KeywordsPage = lazy(() => import("./pages/KeywordsPage"));
const LoginPage = lazy(() => import("./pages/LoginPage"));
const ResetPasswordPage = lazy(() => import("./pages/ResetPasswordPage"));
const SignupPage = lazy(() => import("./pages/SignupPage"));
const ManualPage = lazy(() => import("./pages/ManualPage"));
const NotesPage = lazy(() => import("./pages/NotesPage"));
const ParsersPage = lazy(() => import("./pages/ParsersPage"));
const ReviewPage = lazy(() => import("./pages/ReviewPage"));
const SettingsPage = lazy(() => import("./pages/SettingsPage"));
const StatisticsPage = lazy(() => import("./pages/StatisticsPage"));
const TagsPage = lazy(() => import("./pages/TagsPage"));

/** A page's shape while its code loads: its title, then a block and lines of text. */
function PageSkeleton() {
  return (
    <div className="page">
      <Skeleton
        lines={1}
        style={{ width: 200, marginBottom: 24 }}
      />
      <Skeleton
        block={120}
        lines={4}
      />
    </div>
  );
}

/** The navbar above every page but the login, kept between pages so its buttons don't flicker.
    While logged in, the preferences every browser shares are kept in step with the host's. */
function NavbarLayout() {
  const { credentials, logout } = useAuth();
  const accountId = credentials?.accountId;
  useEffect(() => (accountId ? startWebPreferences() : undefined), [accountId]);
  const page = (
    <Suspense fallback={<PageSkeleton />}>
      <Outlet />
    </Suspense>
  );
  return credentials ? <Navbar onLogout={logout}>{page}</Navbar> : page;
}

class AppErrorBoundary extends Component<{ children: ReactNode }, { error: Error | null }> {
  state: { error: Error | null } = { error: null };

  static getDerivedStateFromError(error: Error): { error: Error } {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("Unhandled UI error:", error, info);
  }

  render() {
    if (!this.state.error) return this.props.children;
    return (
      <div
        className="page"
        role="alert"
      >
        <h1>Something went wrong</h1>
        <p style={{ color: "var(--error)" }}>{this.state.error.message}</p>
        <div style={{ display: "flex", gap: 8 }}>
          <button onClick={() => window.location.reload()}>Reload</button>
          <button
            onClick={() => {
              this.setState({ error: null });
              window.location.assign("/");
            }}
          >
            Go Home
          </button>
        </div>
      </div>
    );
  }
}

export default function App() {
  return (
    <AppErrorBoundary>
      <Suspense fallback={<PageSkeleton />}>
        <AskDialogHost />
        <Routes>
          {DEMO ? (
            // The demo's one account is always logged in
            ["/login", "/signup", "/reset-password"].map((path) => (
              <Route
                key={path}
                path={path}
                element={
                  <Navigate
                    to="/review"
                    replace
                  />
                }
              />
            ))
          ) : (
            <>
              <Route
                path="/login"
                element={<LoginPage />}
              />
              <Route
                path="/signup"
                element={<SignupPage />}
              />
              <Route
                path="/reset-password"
                element={<ResetPasswordPage />}
              />
            </>
          )}
          <Route element={<NavbarLayout />}>
            <Route
              path="/notes"
              element={<NotesPage />}
            />
            <Route
              path="/graph"
              element={<GraphPage />}
            />
            <Route
              path="/cards"
              element={<CardsPage />}
            />
            <Route
              path="/tags"
              element={<TagsPage />}
            />
            <Route
              path="/parsers"
              element={<ParsersPage />}
            />
            <Route
              path="/keywords"
              element={<KeywordsPage />}
            />
            <Route
              path="/image-occlusion"
              element={<ImageOcclusionPage />}
            />
            <Route
              path="/review"
              element={<ReviewPage />}
            />
            <Route
              path="/statistics"
              element={<StatisticsPage />}
            />
            <Route
              path="/settings"
              element={<SettingsPage />}
            />
            <Route
              path="/conflicts"
              element={<ConflictsPage />}
            />
            <Route
              path="/history"
              element={<HistoryPage />}
            />
            <Route
              path="/manual/:page?"
              element={<ManualPage />}
            />
          </Route>
          <Route
            path="*"
            element={
              <Navigate
                to="/review"
                replace
              />
            }
          />
        </Routes>
      </Suspense>
    </AppErrorBoundary>
  );
}
