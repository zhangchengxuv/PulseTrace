#pragma once
#include <windows.h>
#include <filesystem>
#include <string>
namespace pulsetrace {
class CaptionBar {
  public:
    static constexpr int height_dip = 0;
    static constexpr int resize_border_dip = 0;
    static int resize_border(HWND) { return 0; }
    CaptionBar();
    ~CaptionBar();
    CaptionBar(const CaptionBar &) = delete;
    CaptionBar &operator=(const CaptionBar &) = delete;
    void create(HWND window, HINSTANCE instance);
    void theme(const std::string &setting);
    bool message(UINT message, WPARAM w, LPARAM l, LRESULT &result);
    int height() const;
    void layout();
    void paint(HDC dc);
    POINT caption_point() const;
    POINT maximize_point() const;
    bool consume_changed();
    bool transparency() const;
    bool reduced_motion() const;
    bool active() const;
    bool dark() const;
    bool capture_frame(const std::filesystem::path &page, const std::filesystem::path &output);
    const std::string &capture_diagnostic() const;
    COLORREF background() const;
    COLORREF foreground() const;

  private:
    void sync() const;
    void *handle_{};
    mutable bool dark_{true};
    mutable bool active_{true}, transparent_{true}, reduced_motion_{};
    mutable COLORREF bg_{}, fg_{};
    mutable std::string capture_diagnostic_;
};
} // namespace pulsetrace
