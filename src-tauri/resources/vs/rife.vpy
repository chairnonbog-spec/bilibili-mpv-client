# RIFE AI 插帧参考脚本（需安装支持 RIFE 的 VapourSynth 插件，如 vs-rife / rife-ncnn-vulkan）
# 不同插件的函数名与参数略有差异，请按已安装插件的文档调整 model 路径与多线程参数。
import vapoursynth as vs

core = vs.core
# 单帧插值倍率：2 = 帧率翻倍（24->48, 30->60）
MULTIPLIER = 2
# RIFE 模型目录（按实际安装位置修改）
MODEL_PATH = r"C:\Program Files\VapourSynth\models\rife-v4.6"

def rife_interp(clip):
    if hasattr(core, "vsrife"):
        # vs-rife 风格接口
        return core.vsrife.RIFE(
            clip,
            multiplier=MULTIPLIER,
            model_path=MODEL_PATH,
            gpu_id=0,
            gpu_thread=2,
        )
    if hasattr(core, "rife"):
        # rife-ncnn-vulkan 风格接口
        return core.rife.RIFE(clip, factor_num=MULTIPLIER, factor_den=1, model=MODEL_PATH)
    raise RuntimeError("未检测到 RIFE VapourSynth 插件，请安装 vs-rife 或 rife-ncnn-vulkan")

clip = rife_interp(clip)
