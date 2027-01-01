import { describe, expect, it } from "vitest";
import { termDue } from "../src/components/DueDate";

describe("DM21 due date by payment terms", () => {
  it("adds the term days to the document date", () => {
    expect(termDue("2026-03-05", 30)).toBe("2026-04-04");
    expect(termDue("2026-12-20", 15)).toBe("2027-01-04");
    expect(termDue("2026-03-05", 0)).toBe("2026-03-05");
    expect(termDue("", 30)).toBe("");
  });
});
