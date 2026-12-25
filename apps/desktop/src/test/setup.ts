import "@testing-library/jest-dom/vitest";

// jsdom does not implement scrolling.
Element.prototype.scrollIntoView = function scrollIntoView() {};

// jsdom implements neither canvas encoding nor the camera, both of which the
// image capture path uses. Stub just enough for components that touch them to
// render and for the encode step to produce something shaped like a data URL.
HTMLCanvasElement.prototype.toDataURL = function toDataURL() {
  return "data:image/jpeg;base64,/9j/4AAQSkZJRg==";
};
HTMLCanvasElement.prototype.getContext = function getContext() {
  return { drawImage() {} };
} as unknown as HTMLCanvasElement["getContext"];

Object.defineProperty(navigator, "mediaDevices", {
  configurable: true,
  value: {
    getUserMedia: async () => ({ getTracks: () => [] }) as unknown as MediaStream,
  },
});

// Unmount rendered trees between tests (Vitest globals are not enabled).
import { afterEach } from "vitest";
import { cleanup, configure } from "@testing-library/react";
afterEach(() => cleanup());

// How long `findBy*` waits for an element. See the note beside `testTimeout`
// in `vite.config.ts`, which must stay well above this.
configure({ asyncUtilTimeout: 5000 });
