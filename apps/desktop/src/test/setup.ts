import "@testing-library/jest-dom/vitest";

// jsdom does not implement scrolling.
Element.prototype.scrollIntoView = function scrollIntoView() {};

// Unmount rendered trees between tests (Vitest globals are not enabled).
import { afterEach } from "vitest";
import { cleanup } from "@testing-library/react";
afterEach(() => cleanup());
