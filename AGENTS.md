# LightWindow 发布要求

- 每个新版都在 LightWindow 内打开 https://browserbench.org/Speedometer3.0/ 完成跑分。保持同一台参考电脑、WebView2 Runtime、视口和干净的测试资料。记录同一轮测试的上版和新版数据及网页给出的误差范围。
- 跑分用于观察性能变化。明显下降时复测、排查，确认回归后优化，并记录前后结果。
- 使用 Inno Setup 为每个完成验证的版本生成 Windows x64 安装包。构建、性能记录格式和打包命令见 README 的「发布」。
