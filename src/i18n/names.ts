// Names shown from lists whose type is fixed (style moods) or that live in
// libraries the slide and document builders share. They are translated where
// they are shown, with t(name); listing them here is how the word list finds
// them. Add a name here when a style or theme is added.
import { msg } from ".";

export const SHOWN_NAMES = [
  // Slide style moods.
  msg("All"), msg("Clean"), msg("Bold"), msg("Fun"), msg("School"), msg("Dark"),
  // Slide styles, colour themes and document styles.
  msg("Blueprint"), msg("Chalkboard"), msg("Classic"), msg("Comic"), msg("Editorial"), msg("Elegant"),
  msg("Jasmine"), msg("Minimal"), msg("Modern"), msg("Newspaper"), msg("Night"), msg("Notebook"),
  msg("Plain"), msg("Playful"), msg("Retro"), msg("Sage"), msg("Split"), msg("Sticky notes"),
  msg("Tangerine"), msg("Tech"), msg("Wisteria"),
];

// Status lines the app's engine side sends while it answers (chat-activity in
// commands.rs); the chat shows them through t(). Add one here when a new
// emit_chat_activity label is written there.
export const ENGINE_STATUS = [
  msg("Browsing web"), msg("Building PDF attachment"), msg("Checking email draft"), msg("Checking request"),
  msg("Checking revised draft"), msg("Drafting email"), msg("Loading a smaller model"), msg("Loading model"),
  msg("Looking it up"), msg("Preparing confirmation"), msg("Reading memory"), msg("Reading your conversation"),
  msg("Redrafting email"), msg("Waiting for Code to finish…"), msg("Writing answer"), msg("Writing your email"),
];
