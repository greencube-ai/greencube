import { Component, type ErrorInfo, type ReactNode } from "react";

/** An answer that cannot be drawn is shown as it was written. Without this, one formula took the whole app to the crash
 *  screen, and again each time that chat was opened. New text (an answer still being written) is tried again. */
export class PlainIfItFails extends Component<{ text: string; inline?: boolean; children: ReactNode }, { text: string; failed: boolean }> {
  state = { text: this.props.text, failed: false };

  static getDerivedStateFromError() {
    return { failed: true };
  }

  static getDerivedStateFromProps(props: { text: string }, state: { text: string }) {
    return props.text === state.text ? null : { text: props.text, failed: false };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("An answer could not be drawn, shown as plain text:", error, info.componentStack);
  }

  render() {
    if (!this.state.failed) return this.props.children;
    return this.props.inline ? <span>{this.props.text}</span> : <div className="gc-md whitespace-pre-wrap">{this.props.text}</div>;
  }
}
