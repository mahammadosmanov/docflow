import { describe, expect, it } from "vitest";
import {
  fireEvent,
  render,
  screen,
  within,
} from "@testing-library/react";
import { App } from "./App";
import { interceptMockBridge, signIn, registerAppTestCleanup } from "./test/appTestSupport";

registerAppTestCleanup();

describe("DocFlow shell: home screen filters", () => {
  it("filters operations by search text and category pills on home screen", async () => {
    render(<App />);
    await signIn();

    const searchInput = screen.getByPlaceholderText("İşlem ara…");
    expect(searchInput).toBeVisible();

    fireEvent.change(searchInput, { target: { value: "Yazdır" } });
    expect(
      screen.getByRole("button", { name: /Birden fazla dosya yazdır/ }),
    ).toBeVisible();
    expect(
      screen.queryByRole("button", { name: /^Hızlı RFI Taraması/ }),
    ).not.toBeInTheDocument();

    fireEvent.change(searchInput, { target: { value: "" } });
    expect(
      screen.getByRole("button", { name: /^Hızlı RFI Taraması/ }),
    ).toBeVisible();

    const chipsContainer = document.querySelector(".category-filter-chips")!;
    const scansChip = within(chipsContainer as HTMLElement).getByRole("button", {
      name: /Taramalar ve PDF/,
    });
    fireEvent.click(scansChip);
    expect(scansChip).toHaveClass("active");
    expect(
      screen.getByRole("button", { name: /^Hızlı RFI Taraması/ }),
    ).toBeVisible();
    expect(
      screen.queryByRole("button", { name: /Birden fazla dosya yazdır/ }),
    ).not.toBeInTheDocument();
  });

  it("offers the signed-in user's recent operations as shortcuts", async () => {
    interceptMockBridge((method) =>
      method === "history/list"
        ? {
            handled: true,
            value: {
              rows: ["rfi.process_scans_fast_covers", "files.batch_print"].map((opId) => ({
                opId,
                fromCloud: false,
              })),
            },
          }
        : { handled: false },
    );
    render(<App />);
    await signIn();

    const recent = await screen.findByRole("navigation", {
      name: "Son kullanılanlar",
    });
    // The primary scan has its own card, so it is not repeated here.
    expect(within(recent).queryByRole("button", { name: /Hızlı RFI Taraması/ })).toBeNull();
    fireEvent.click(
      within(recent).getByRole("button", { name: /Birden fazla dosya yazdır/ }),
    );
    expect(
      await screen.findByRole("heading", { name: /Yapılandır/ }),
    ).toBeVisible();
  });

  it("pins an operation to the top and unpins it again", async () => {
    render(<App />);
    await signIn();
    const titles = () =>
      [...document.querySelectorAll(".operation-row strong")].map((node) => node.textContent);
    const original = titles();
    const pin = screen.getByRole("button", {
      name: "Başa sabitle",
      description: "Birden fazla dosya yazdır",
    });
    expect(original[0]).not.toBe("Birden fazla dosya yazdır");

    fireEvent.click(pin);
    fireEvent.click(await screen.findByRole("button", { name: "Sabitlemeyi kaldır" }));
    await screen.findByRole("button", {
      name: "Başa sabitle",
      description: "Birden fazla dosya yazdır",
    });
    expect(titles()).toEqual(original);
  });

  it("puts the pinned operation first", async () => {
    render(<App />);
    await signIn();
    fireEvent.click(
      screen.getByRole("button", { name: "Başa sabitle", description: "Birden fazla dosya yazdır" }),
    );
    await screen.findByRole("button", { name: "Sabitlemeyi kaldır" });
    expect(document.querySelector(".operation-row strong")).toHaveTextContent(
      "Birden fazla dosya yazdır",
    );
  });
});

describe("DocFlow shell: quick search", () => {
  const search = async (text: string) => {
    fireEvent.keyDown(window, { key: "k", ctrlKey: true });
    const input = await screen.findByRole("combobox", { name: /İşlem, sayfa, şablon/ });
    fireEvent.change(input, { target: { value: text } });
    return input;
  };

  it("opens an operation without running it", async () => {
    render(<App />);
    await signIn();
    fireEvent.keyDown(await search("birden fazla"), { key: "Enter" });
    expect(await screen.findByRole("heading", { name: "Yapılandır" })).toBeVisible();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("opens a settings group and a shared template", async () => {
    render(<App />);
    await signIn();
    fireEvent.keyDown(await search("yazı boyutu"), { key: "Enter" });
    await screen.findByRole("heading", { name: "Ayarlar" });
    expect(document.getElementById("settings-fontSize")).toHaveFocus();

    await search("QM-FRM-001");
    fireEvent.click(await screen.findByRole("option", { name: /QM-FRM-001/ }));
    expect(await screen.findByRole("heading", { name: "Yapılandır" })).toBeVisible();
  });
});
